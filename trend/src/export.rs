//! Render the chart's actual styled cells, not a second chart implementation.

use std::fmt::Write as _;
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::sync::{Arc, OnceLock};

use resvg::{tiny_skia, usvg};

use crate::error::{Error, Result};
use crate::frame::Frame;
use crate::theme::{rgb, Tone};

// At the default width, this gives a 1,440 px PNG and legible labels on a slide.
const CELL_W: usize = 9;
const CELL_H: usize = 18;
const BASELINE: usize = 14;
const FONT: &str = "DejaVu Sans Mono";

#[derive(Clone, Copy)]
pub(crate) enum Image {
    Svg,
    Png,
}

impl Image {
    pub(crate) fn for_path(path: &Path) -> Result<Self> {
        match path
            .extension()
            .and_then(|s| s.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("svg") => Ok(Self::Svg),
            Some("png") => Ok(Self::Png),
            _ => Err(Error::new("--out needs a path ending in .svg or .png")),
        }
    }

    fn bytes(self, frame: &Frame) -> Result<Vec<u8>> {
        let svg = svg(frame);
        match self {
            Self::Svg => Ok(svg.into_bytes()),
            Self::Png => png(&svg),
        }
    }

    pub(crate) fn save(self, frame: &Frame, path: &Path) -> Result<()> {
        write_new(path, &self.bytes(frame)?)
            .map_err(|e| Error::new(format!("cannot save {}: {e}", path.display())))
    }

    /// Explore never overwrites an existing file, nor asks for a filename first.
    pub(crate) fn save_next(self, frame: &Frame) -> Result<String> {
        let ext = match self {
            Self::Svg => "svg",
            Self::Png => "png",
        };
        let bytes = self.bytes(frame)?;
        for i in 1..=1000 {
            let name = if i == 1 {
                format!("chart.{ext}")
            } else {
                format!("chart-{i}.{ext}")
            };
            match write_new(Path::new(&name), &bytes) {
                Ok(()) => return Ok(name),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(Error::new(format!("cannot save {name}: {e}"))),
            }
        }
        Err(Error::new(format!(
            "no unused chart filename ending in .{ext}"
        )))
    }
}

fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::File::create_new(path)?.write_all(bytes)
}

fn color(i: u8) -> String {
    let (r, g, b) = rgb(i);
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn escape(svg: &mut String, text: impl IntoIterator<Item = char>) {
    for ch in text {
        match ch {
            '&' => svg.push_str("&amp;"),
            '<' => svg.push_str("&lt;"),
            '>' => svg.push_str("&gt;"),
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => svg.push('\u{fffd}'),
            c => svg.push(c),
        }
    }
}

fn svg(frame: &Frame) -> String {
    let canvas = &frame.canvas;
    let w = canvas.width * CELL_W;
    let h = canvas.height * CELL_H;
    let ground = frame.theme.tone(Tone::Ground);
    let ink = frame.theme.tone(Tone::Title);
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" role=\"img\"><title>Trend chart</title>\n<rect width=\"{w}\" height=\"{h}\" fill=\"{}\"/>\n",
        color(ground),
    );
    // Background paint uses cell positions, including the continuation cell of
    // a wide character. Draw all of it first so it cannot cover the glyph ink.
    for row in 0..canvas.height {
        let y = row * CELL_H;
        let cells = canvas.row(row);
        let bg = |i: usize| {
            frame
                .theme
                .style(cells[i].role, cells[i].series)
                .bg
                .unwrap_or(ground)
        };
        let mut col = 0;
        while col < cells.len() {
            let c = bg(col);
            let end = (col + 1..cells.len())
                .find(|&i| bg(i) != c)
                .unwrap_or(cells.len());
            if c != ground {
                let _ = writeln!(
                    svg,
                    "<rect x=\"{}\" y=\"{y}\" width=\"{}\" height=\"{CELL_H}\" fill=\"{}\"/>",
                    col * CELL_W,
                    (end - col) * CELL_W,
                    color(c)
                );
            }
            col = end;
        }
    }
    let _ = writeln!(
        svg,
        "<g font-family=\"{FONT}, monospace\" font-size=\"15\" xml:space=\"preserve\">"
    );
    for row in 0..canvas.height {
        let y = row * CELL_H;
        let cells = canvas.row(row);
        let mut col = 0;
        while col < cells.len() {
            let cell = &cells[col];
            let x = col * CELL_W;
            col += 1;
            let Some(ch) = Frame::visible(cell, frame.surface) else {
                continue;
            };
            if ch == ' ' && cell.marks.is_empty() {
                continue;
            }
            let style = frame.theme.style(cell.role, cell.series);
            let fill = color(style.fg.unwrap_or(ink));
            if !plot_glyph(&mut svg, ch, x, y, &fill) {
                let bold = if style.bold {
                    " font-weight=\"bold\""
                } else {
                    ""
                };
                let _ = write!(
                    svg,
                    "<text x=\"{x}\" y=\"{}\" fill=\"{fill}\"{bold}>",
                    y + BASELINE
                );
                escape(&mut svg, std::iter::once(ch).chain(cell.marks.chars()));
                // Keep ordinary words together as searchable/selectable SVG
                // text, but anchor wide glyphs individually to their cells.
                if ch.is_ascii_graphic() && !cell.under && cell.marks.is_empty() {
                    while let Some(next) = cells.get(col) {
                        if next.under
                            || !next.marks.is_empty()
                            || frame.theme.style(next.role, next.series) != style
                        {
                            break;
                        }
                        let Some(ch) = Frame::visible(next, frame.surface)
                            .filter(|c| c.is_ascii_graphic() || *c == ' ')
                        else {
                            break;
                        };
                        escape(&mut svg, [ch]);
                        col += 1;
                    }
                }
                svg.push_str("</text>\n");
            }
            if cell.under {
                let width = CELL_W * crate::width::char_width(ch);
                let _ = writeln!(
                    svg,
                    "<rect x=\"{x}\" y=\"{}\" width=\"{width}\" height=\"1\" fill=\"{fill}\"/>",
                    y + BASELINE + 2
                );
            }
        }
    }
    svg.push_str("</g></svg>\n");
    svg
}

/// Geometric marks keep their positions even when a viewer substitutes fonts.
fn plot_glyph(svg: &mut String, ch: char, x: usize, y: usize, fill: &str) -> bool {
    match ch {
        '\u{2800}'..='\u{28ff}' => {
            let mask = ch as u32 - 0x2800;
            for (bit, (dx, dy)) in [
                (2, 2),
                (2, 7),
                (2, 11),
                (7, 2),
                (7, 7),
                (7, 11),
                (2, 16),
                (7, 16),
            ]
            .into_iter()
            .enumerate()
            {
                if mask & (1 << bit) != 0 {
                    let _ = writeln!(
                        svg,
                        "<circle cx=\"{}\" cy=\"{}\" r=\"1.15\" fill=\"{fill}\"/>",
                        x + dx,
                        y + dy
                    );
                }
            }
        }
        '▁'..='█' => {
            let eighths = ch as u32 - '▁' as u32 + 1;
            let height = (CELL_H as f32) * (eighths as f32) / 8.0;
            let _ = writeln!(
                svg,
                "<rect x=\"{x}\" y=\"{}\" width=\"{CELL_W}\" height=\"{height}\" fill=\"{fill}\"/>",
                (y + CELL_H) as f32 - height
            );
        }
        '▀' => {
            let _ = writeln!(
                svg,
                "<rect x=\"{x}\" y=\"{y}\" width=\"{CELL_W}\" height=\"{}\" fill=\"{fill}\"/>",
                CELL_H / 2
            );
        }
        _ => return false,
    }
    true
}

fn png(svg: &str) -> Result<Vec<u8>> {
    static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    let fontdb = FONTS.get_or_init(|| {
        let mut fonts = usvg::fontdb::Database::new();
        fonts.load_font_data(include_bytes!("../assets/DejaVuSansMono.ttf").to_vec());
        fonts.load_font_data(include_bytes!("../assets/DejaVuSansMono-Bold.ttf").to_vec());
        // Also look for system glyphs outside the bundled fonts (e.g. CJK).
        fonts.load_system_fonts();
        fonts.set_monospace_family(FONT);
        Arc::new(fonts)
    });
    let options = usvg::Options {
        font_family: FONT.into(),
        fontdb: Arc::clone(fontdb),
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(svg, &options)
        .map_err(|e| Error::new(format!("cannot render chart: {e}")))?;
    let (w, h) = (tree.size().width(), tree.size().height());
    // Keep dense charts sharp without allocating an unbounded bitmap.
    let zoom = 2.0_f32
        .min(8192.0 / w.max(h))
        .min((24_000_000.0 / (w * h)).sqrt());
    let mut pix = tiny_skia::Pixmap::new((w * zoom).ceil() as u32, (h * zoom).ceil() as u32)
        .ok_or_else(|| Error::new("cannot allocate chart image"))?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(zoom, zoom),
        &mut pix.as_mut(),
    );
    pix.encode_png()
        .map_err(|e| Error::new(format!("cannot encode PNG: {e}")))
}
