//! The terminal of `trend explore`: raw keys, the mouse, its size, and giving
//! it back as it was however the program ends.

use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Enter,
    Esc,
    Backspace,
    Tab,
    Delete,
    /// Ctrl and a letter.
    Ctrl(char),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mouse {
    Move,
    Press,
    Drag,
    /// The middle or the right button.
    PanPress,
    PanDrag,
    Release,
    WheelUp,
    WheelDown,
    WheelLeft,
    WheelRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Key { key: Key, shift: bool },
    /// The cell, counted from 0.
    Mouse { what: Mouse, x: usize, y: usize },
    /// The terminal is gone.
    Closed,
}

fn plain(key: Key) -> Event {
    Event::Key { key, shift: false }
}

/// Take the events off the front of `bytes`. What may be the start of a longer
/// sequence stays there, unless `last` says that nothing more came.
pub fn decode(bytes: &mut Vec<u8>, last: bool) -> Vec<Event> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let rest = &bytes[at..];
        match one(rest) {
            Some((event, used)) => {
                out.extend(event);
                at += used;
            }
            None if last => {
                // An Esc on its own, or half of a character: never waited for.
                if rest[0] == 0x1b {
                    out.push(plain(Key::Esc));
                }
                at += if rest[0] == 0x1b && rest.len() > 1 { rest.len() } else { 1 };
            }
            None => break,
        }
    }
    bytes.drain(..at);
    out
}

/// The first event and its length; `None` when more bytes are needed.
fn one(b: &[u8]) -> Option<(Option<Event>, usize)> {
    let key = |k: Key, n: usize| Some((Some(plain(k)), n));
    match b[0] {
        b'\r' | b'\n' => key(Key::Enter, 1),
        b'\t' => key(Key::Tab, 1),
        0x7f | 0x08 => key(Key::Backspace, 1),
        0x1b => sequence(b),
        c @ 1..=26 => key(Key::Ctrl((b'a' + c - 1) as char), 1),
        0..=31 => Some((None, 1)),
        c => {
            let n = match c {
                0..=0x7f => 1,
                0xc0..=0xdf => 2,
                0xe0..=0xef => 3,
                0xf0..=0xf7 => 4,
                _ => return Some((None, 1)),
            };
            let text = b.get(..n)?;
            let ch = std::str::from_utf8(text).ok().and_then(|s| s.chars().next());
            Some((ch.map(|c| plain(Key::Char(c))), n))
        }
    }
}

fn sequence(b: &[u8]) -> Option<(Option<Event>, usize)> {
    let second = *b.get(1)?;
    if second != b'[' && second != b'O' {
        // Esc, and then something of its own.
        return Some((Some(plain(Key::Esc)), 1));
    }
    let end = 2 + b[2..].iter().position(|c| (0x40..=0x7e).contains(c))?;
    let (body, last) = (&b[2..end], b[end]);
    let text = std::str::from_utf8(body).unwrap_or("");
    let used = end + 1;
    if let Some(mouse) = text.strip_prefix('<') {
        return Some((mouse_event(mouse, last), used));
    }
    let numbers: Vec<u32> = text.split(';').map(|n| n.parse().unwrap_or(0)).collect();
    // `1;2A` is shift and up; some send `ESC [ a` for it.
    let shift = numbers.get(1).is_some_and(|m| m.saturating_sub(1) & 1 == 1);
    let key = match (last, numbers.first()) {
        (b'A', _) => Key::Up,
        (b'B', _) => Key::Down,
        (b'C', _) => Key::Right,
        (b'D', _) => Key::Left,
        (b'H', _) | (b'~', Some(1 | 7)) => Key::Home,
        (b'F', _) | (b'~', Some(4 | 8)) => Key::End,
        (b'~', Some(3)) => Key::Delete,
        (b'~', Some(5)) => Key::PageUp,
        (b'~', Some(6)) => Key::PageDown,
        (b'M', _) => Key::Enter,
        _ => return Some((None, used)),
    };
    Some((Some(Event::Key { key, shift }), used))
}

fn mouse_event(text: &str, last: u8) -> Option<Event> {
    let mut n = text.split(';').map(|n| n.parse::<usize>().ok());
    let (button, x, y) = (n.next()??, n.next()??, n.next()??);
    let shift = button & 4 != 0;
    let what = match (button & !(4 | 8 | 16), last) {
        (64, _) if shift => Mouse::WheelLeft,
        (65, _) if shift => Mouse::WheelRight,
        (64, _) => Mouse::WheelUp,
        (65, _) => Mouse::WheelDown,
        (66, _) => Mouse::WheelLeft,
        (67, _) => Mouse::WheelRight,
        (_, b'm') => Mouse::Release,
        (0, _) => Mouse::Press,
        (1 | 2, _) => Mouse::PanPress,
        (32, _) => Mouse::Drag,
        (33 | 34, _) => Mouse::PanDrag,
        (35, _) => Mouse::Move,
        _ => return None,
    };
    Some(Event::Mouse { what, x: x.saturating_sub(1), y: y.saturating_sub(1) })
}

const ENTER: &str = "\x1b[?1049h\x1b[?25l\x1b[?1000h\x1b[?1002h\x1b[?1003h\x1b[?1006h\x1b[2J";
const LEAVE: &str = "\x1b[?1006l\x1b[?1003l\x1b[?1002l\x1b[?1000l\x1b[0m\x1b[?25h\x1b[?1049l";

/// Set by a signal that asks the program to end.
static SIGNAL: AtomicI32 = AtomicI32::new(0);
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// The signal that asked the program to end, if one did.
pub fn signalled() -> Option<i32> {
    Some(SIGNAL.load(Ordering::Relaxed)).filter(|&s| s != 0)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod sys {
    use std::os::raw::{c_int, c_ulong};
    use std::sync::Mutex;

    #[cfg(target_os = "macos")]
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Termios {
        pub iflag: c_ulong,
        pub oflag: c_ulong,
        pub cflag: c_ulong,
        pub lflag: c_ulong,
        pub cc: [u8; 20],
        speed: [c_ulong; 2],
    }
    #[cfg(target_os = "macos")]
    mod n {
        use std::os::raw::c_ulong;
        pub const IFLAG: c_ulong = 0x2 | 0x20 | 0x40 | 0x80 | 0x100 | 0x200;
        pub const LFLAG: c_ulong = 0x8 | 0x80 | 0x100 | 0x400;
        pub const VMIN: usize = 16;
        pub const VTIME: usize = 17;
        pub const TIOCGWINSZ: c_ulong = 0x4008_7468;
        pub const SIGTSTP: i32 = 18;
    }
    #[cfg(target_os = "linux")]
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Termios {
        pub iflag: u32,
        pub oflag: u32,
        pub cflag: u32,
        pub lflag: u32,
        line: u8,
        pub cc: [u8; 32],
        speed: [u32; 2],
    }
    #[cfg(target_os = "linux")]
    mod n {
        use std::os::raw::c_ulong;
        pub const IFLAG: u32 = 0x2 | 0x20 | 0x40 | 0x80 | 0x100 | 0x400;
        pub const LFLAG: u32 = 0x1 | 0x2 | 0x8 | 0x8000;
        pub const VMIN: usize = 6;
        pub const VTIME: usize = 5;
        pub const TIOCGWINSZ: c_ulong = 0x5413;
        pub const SIGTSTP: i32 = 20;
    }

    extern "C" {
        fn tcgetattr(fd: c_int, t: *mut Termios) -> c_int;
        fn tcsetattr(fd: c_int, how: c_int, t: *const Termios) -> c_int;
        fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
        fn signal(sig: c_int, handler: usize) -> usize;
        fn kill(pid: c_int, sig: c_int) -> c_int;
    }

    static SAVED: Mutex<Option<(c_int, Termios)>> = Mutex::new(None);

    extern "C" fn asked_to_end(sig: c_int) {
        super::SIGNAL.store(sig, std::sync::atomic::Ordering::Relaxed);
    }

    /// Keys as they are pressed; false when `fd` is no terminal.
    pub fn raw(fd: c_int) -> bool {
        // SAFETY: `t` is a whole termios of this system, filled by tcgetattr
        // before it is read; the handler only stores into an atomic.
        unsafe {
            let mut t: Termios = std::mem::zeroed();
            if tcgetattr(fd, &mut t) != 0 {
                return false;
            }
            *SAVED.lock().unwrap_or_else(|e| e.into_inner()) = Some((fd, t));
            t.iflag &= !n::IFLAG;
            t.lflag &= !n::LFLAG;
            // A read waits a tenth of a second at most: that tells Esc alone
            // from the start of an arrow key.
            t.cc[n::VMIN] = 0;
            t.cc[n::VTIME] = 1;
            for sig in [1, 2, 15] {
                signal(sig, asked_to_end as extern "C" fn(c_int) as usize);
            }
            tcsetattr(fd, 0, &t) == 0
        }
    }

    pub fn restore() {
        // Never waits: a panic may have come while the lock was held.
        if let Ok(saved) = SAVED.try_lock() {
            if let Some((fd, t)) = *saved {
                // SAFETY: the struct is the one tcgetattr filled.
                unsafe { tcsetattr(fd, 0, &t) };
            }
        }
    }

    /// Columns and rows.
    pub fn size(fd: c_int) -> Option<(usize, usize)> {
        let mut size = [0u16; 4];
        // SAFETY: a winsize is four u16.
        let ok = unsafe { ioctl(fd, n::TIOCGWINSZ, size.as_mut_ptr()) } == 0;
        (ok && size[0] > 0 && size[1] > 0).then_some((size[1] as usize, size[0] as usize))
    }

    /// Stop, as Ctrl-Z does, until the shell brings the program back.
    pub fn stop() {
        // SAFETY: signals this process group, as the terminal would.
        unsafe { kill(0, n::SIGTSTP) };
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
mod sys {
    pub fn raw(_: i32) -> bool {
        false
    }
    pub fn restore() {}
    pub fn size(_: i32) -> Option<(usize, usize)> {
        None
    }
    pub fn stop() {}
}

#[cfg(unix)]
fn fd(file: &std::fs::File) -> i32 {
    use std::os::fd::AsRawFd;
    file.as_raw_fd()
}
#[cfg(not(unix))]
fn fd(_: &std::fs::File) -> i32 {
    -1
}

/// The terminal while the program has it. Dropping it gives it back.
pub struct Terminal {
    tty: std::fs::File,
}

/// Give the terminal back. Safe to call at any time, and twice.
pub fn give_back() {
    if ACTIVE.swap(false, Ordering::SeqCst) {
        // Not through the locked stdout: a panic may come while it is held.
        if let Ok(mut tty) = std::fs::OpenOptions::new().write(true).open("/dev/tty") {
            let _ = tty.write_all(LEAVE.as_bytes());
            let _ = tty.flush();
        }
        sys::restore();
    }
}

impl Terminal {
    /// Take the terminal: `None` when there is none to take.
    pub fn take() -> Option<Terminal> {
        let tty = std::fs::OpenOptions::new().read(true).write(true).open("/dev/tty").ok()?;
        sys::size(fd(&tty))?;
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            // The message is of use only on the screen the user goes back to.
            let had = ACTIVE.load(Ordering::SeqCst);
            give_back();
            before(info);
            if had {
                std::process::exit(101);
            }
        }));
        let mut terminal = Terminal { tty };
        terminal.enter().then_some(terminal)
    }

    fn enter(&mut self) -> bool {
        if !sys::raw(fd(&self.tty)) {
            return false;
        }
        ACTIVE.store(true, Ordering::SeqCst);
        self.write(ENTER)
    }

    pub fn write(&mut self, text: &str) -> bool {
        self.tty.write_all(text.as_bytes()).and_then(|()| self.tty.flush()).is_ok()
    }

    /// Columns and rows.
    pub fn size(&self) -> (usize, usize) {
        sys::size(fd(&self.tty)).unwrap_or((80, 24))
    }

    /// Ctrl-Z: give the terminal back, stop, and take it again.
    pub fn stop(&mut self) {
        give_back();
        sys::stop();
        // Signals are delivered at once; the pause is for a slow shell.
        std::thread::sleep(Duration::from_millis(50));
        self.enter();
    }

    /// Read keys on a thread of their own for as long as the program runs.
    pub fn listen<T: From<Event> + Send + 'static>(&self, to: Sender<T>) {
        let Ok(mut tty) = self.tty.try_clone() else { return };
        std::thread::spawn(move || {
            let mut held: Vec<u8> = Vec::new();
            let mut chunk = [0u8; 4096];
            let mut dead = 0;
            loop {
                let start = Instant::now();
                let (n, failed) = match tty.read(&mut chunk) {
                    Ok(n) => (n, false),
                    Err(e) => (0, e.kind() != std::io::ErrorKind::Interrupted),
                };
                held.extend_from_slice(&chunk[..n]);
                for event in decode(&mut held, n == 0) {
                    if to.send(event.into()).is_err() {
                        return;
                    }
                }
                // A read that ends at once with nothing, again and again, is
                // that of a terminal that is gone.
                let early = n == 0 && start.elapsed() < Duration::from_millis(20);
                dead = if early || failed { dead + 1 } else { 0 };
                if dead > 50 {
                    let _ = to.send(Event::Closed.into());
                    return;
                }
                if early {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        });
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        give_back();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(text: &str) -> Vec<Event> {
        decode(&mut text.as_bytes().to_vec(), true)
    }

    #[test]
    fn keys_and_mouse() {
        assert_eq!(all("q"), [plain(Key::Char('q'))]);
        assert_eq!(all("é"), [plain(Key::Char('é'))]);
        assert_eq!(all("\x1b[A\x1bOB"), [plain(Key::Up), plain(Key::Down)]);
        assert_eq!(all("\x1b[1;2C"), [Event::Key { key: Key::Right, shift: true }]);
        assert_eq!(all("\x03"), [plain(Key::Ctrl('c'))]);
        assert_eq!(all("\x1b"), [plain(Key::Esc)]);
        assert_eq!(all("\x1b[<35;10;5M"), [Event::Mouse { what: Mouse::Move, x: 9, y: 4 }]);
        assert_eq!(all("\x1b[<64;1;1M"), [Event::Mouse { what: Mouse::WheelUp, x: 0, y: 0 }]);
        assert_eq!(all("\x1b[<0;3;4m"), [Event::Mouse { what: Mouse::Release, x: 2, y: 3 }]);
    }

    #[test]
    fn a_sequence_cut_in_two_is_one_key() {
        let mut bytes = b"\x1b[1;".to_vec();
        assert_eq!(decode(&mut bytes, false), []);
        bytes.extend_from_slice(b"2D");
        assert_eq!(decode(&mut bytes, false), [Event::Key { key: Key::Left, shift: true }]);
        assert!(bytes.is_empty());
    }

    #[test]
    fn garbage_never_stalls() {
        for bytes in [&b"\xff\xfe"[..], b"\x1b[999999", b"\x1b[<1;", b"\xe2\x82", b"\0\x1c"] {
            let mut held = bytes.to_vec();
            decode(&mut held, true);
            assert!(held.is_empty(), "{bytes:?}");
        }
    }
}
