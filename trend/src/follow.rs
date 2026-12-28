//! `--follow`: redraw a chart in place as its input grows.

use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::error::Result;

/// What is on the screen.
#[derive(Default)]
struct Screen {
    last: String,
    rows: usize,
}

impl Screen {
    /// Write `frame` over the one before it, unless they are the same.
    fn show(&mut self, out: &mut dyn Write, frame: &str) -> std::io::Result<()> {
        if frame == self.last {
            return Ok(());
        }
        let mut bytes = String::from("\x1b[?2026h");
        if self.rows > 0 {
            bytes.push_str(&format!("\x1b[{}A", self.rows));
        }
        let mut rows = 0;
        for line in frame.lines() {
            bytes.push_str(line);
            bytes.push_str("\x1b[K\n");
            rows += 1;
        }
        if rows < self.rows {
            bytes.push_str("\x1b[J");
        }
        bytes.push_str("\x1b[?2026l");
        out.write_all(bytes.as_bytes())?;
        out.flush()?;
        self.last = frame.to_string();
        self.rows = rows;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Rounds {
    /// Stop after this many rounds.
    pub limit: Option<usize>,
    /// The input may not have arrived yet: keep waiting through errors until
    /// the last round.
    pub patient: bool,
}

/// Draw a frame, wait, and again. `wait` returns true when the input has
/// ended: one more frame is drawn then. A failed frame leaves the screen as it
/// is; with nothing on it yet, the error is returned (at once, or when
/// patient, after the last round). A closed output ends the loop.
pub fn follow(
    frame: &mut dyn FnMut() -> Result<String>,
    out: &mut dyn Write,
    wait: &mut dyn FnMut() -> bool,
    rounds: Rounds,
) -> Result<()> {
    let mut screen = Screen::default();
    let (mut round, mut ended) = (0, false);
    loop {
        round += 1;
        let done = ended || rounds.limit.is_some_and(|n| round >= n);
        match frame() {
            Ok(text) => {
                if screen.show(out, &text).is_err() {
                    return Ok(());
                }
            }
            Err(e) if screen.rows == 0 && (done || !rounds.patient) => return Err(e),
            Err(_) => {}
        }
        if done {
            return Ok(());
        }
        ended = wait();
    }
}

/// Bytes read so far from a stream, filled by another thread.
#[derive(Default)]
struct Arrived {
    bytes: Mutex<Vec<u8>>,
    closed: AtomicBool,
}

impl Arrived {
    fn fill(&self, reader: &mut dyn Read) {
        let mut chunk = vec![0; 1 << 16];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => self.lock().extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        self.closed.store(true, Ordering::Release);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<u8>> {
        self.bytes.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    /// What can be drawn: while the stream is open, whole lines only.
    fn snapshot(&self) -> Vec<u8> {
        let closed = self.closed();
        let bytes = self.lock();
        let end = if closed {
            bytes.len()
        } else {
            bytes.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1)
        };
        bytes[..end].to_vec()
    }

    /// Sleep for `most`, less if the stream closes, or (with `or_data`) soon
    /// after its first line. True when it has closed.
    fn wait(&self, most: Duration, or_data: bool) -> bool {
        let start = Instant::now();
        let step = Duration::from_millis(20);
        while !self.closed() && start.elapsed() < most {
            if or_data && start.elapsed() >= step * 5 && self.lock().contains(&b'\n') {
                break;
            }
            std::thread::sleep(step.min(most));
        }
        self.closed()
    }
}

/// Follow a file (`path`) or, without one, a stream. `draw` makes a frame,
/// reading the reader it is given when there is no path.
pub fn run(
    path: Option<&str>,
    reader: &mut (dyn Read + Send),
    every: Duration,
    limit: Option<usize>,
    draw: &mut dyn FnMut(&mut (dyn Read + Send)) -> Result<String>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<()> {
    if path.is_some_and(|p| p != "-") {
        let rounds = Rounds {
            limit,
            patient: false,
        };
        return follow(
            &mut || draw(&mut std::io::empty()),
            out,
            &mut || {
                std::thread::sleep(every);
                false
            },
            rounds,
        );
    }
    let arrived = Arrived::default();
    std::thread::scope(|scope| {
        scope.spawn(|| arrived.fill(reader));
        stream(&arrived, every, limit, draw, out, err)
    })
}

/// Like [`run`] for the command line's real stdin: the reader thread is
/// detached and owns `std::io::stdin()`, so `follow` returning ends the
/// program at once even while the pipe stays open.
pub fn run_stdin(
    path: Option<&str>,
    every: Duration,
    limit: Option<usize>,
    draw: &mut dyn FnMut(&mut (dyn Read + Send)) -> Result<String>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<()> {
    if path.is_some_and(|p| p != "-") {
        return run(path, &mut std::io::empty(), every, limit, draw, out, err);
    }
    let arrived = Arc::new(Arrived::default());
    let shared = Arc::clone(&arrived);
    std::thread::spawn(move || shared.fill(&mut std::io::stdin()));
    stream(&arrived, every, limit, draw, out, err)
}

/// The stream half of [`run`]: draw frames from what has arrived until the
/// limit is reached or the output closes.
fn stream(
    arrived: &Arrived,
    every: Duration,
    limit: Option<usize>,
    draw: &mut dyn FnMut(&mut (dyn Read + Send)) -> Result<String>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<()> {
    arrived.wait(every, true);
    let (mut drawn, mut told) = (false, false);
    let mut frame = || {
        let bytes = arrived.snapshot();
        let result = draw(&mut bytes.as_slice());
        match &result {
            Ok(_) => drawn = true,
            // Say once why nothing shows yet: it may never.
            Err(e) if !drawn && !told && !bytes.is_empty() && !arrived.closed() => {
                told = true;
                let _ = writeln!(err, "waiting for more input: {e}");
            }
            Err(_) => {}
        }
        result
    };
    let rounds = Rounds {
        limit,
        patient: true,
    };
    follow(&mut frame, out, &mut || arrived.wait(every, false), rounds)
}
