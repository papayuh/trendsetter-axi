//! What the eye makes of a finished picture: ink too close to its ground, lines
//! run into each other.

use crate::canvas::{Cell, Role};
use crate::frame::{Frame, Surface};
use crate::theme::{luminance, rgb, Theme, Tone};

/// The least contrast of a mark that carries meaning, and of the names on it.
const LEAST: f64 = 3.0;
/// How much more each tone of a scatter stands out than the one below it.
const STEP: f64 = 1.15;

/// The headline as it stands on the card.
pub(super) fn headline(frame: &Frame) -> String {
    let canvas = &frame.canvas;
    let mut said = String::new();
    for y in 0..canvas.height {
        let row = canvas.row(y).iter().filter(|c| c.role == Role::Summary && !c.continuation);
        let text: String = row.map(|c| c.ch).collect();
        if !text.trim().is_empty() {
            said += if said.is_empty() { "" } else { " " };
            said += text.trim();
        }
    }
    said
}

/// Whether a cell is the ink of a line, and of which.
fn owner(cell: &Cell) -> Option<usize> {
    let ink = match cell.role {
        Role::Mark => true,
        Role::Paint { fg, .. } => matches!(fg, Tone::Series(_) | Tone::Faint(_) | Tone::Quiet),
        _ => false,
    };
    cell.series.filter(|_| ink && cell.ch != ' ')
}

/// The columns that are looked at together.
const NEAR: usize = 5;
/// The part of the plot over which lines may run into each other: one of two is
/// told from the other sooner than from several.
const TANGLED: f64 = 0.2;
const TANGLED_TWO: f64 = 0.3;

/// How often two lines change places before they are run into each other: lines
/// side by side, as a price and the same price without inflation, are not.
const OVER: usize = 2;

/// How often one line comes to lie above the other after it lay below.
fn changes(a: &[Option<(usize, usize, usize)>], b: &[Option<(usize, usize, usize)>]) -> usize {
    let middle = |s: &(usize, usize, usize)| s.0 + s.1;
    let sides = a.iter().zip(b).filter_map(|(a, b)| Some(middle(a.as_ref()?).cmp(&middle(b.as_ref()?))));
    let apart: Vec<_> = sides.filter(|s| s.is_ne()).collect();
    apart.windows(2).filter(|w| w[0] != w[1]).count()
}

/// Whether several lines go up and down through one another, so that none can
/// be followed. Calm lines that lie on one another are alike, which a note says.
pub(super) fn tangled(frame: &Frame) -> bool {
    let [plot] = &frame.meta.plots[..] else {
        return false;
    };
    let lines = plot.series.len();
    if lines < 2 || plot.w < 2 * NEAR {
        return false;
    }
    // The highest and lowest row of each line in each column, and how many.
    let mut held: Vec<Vec<Option<(usize, usize, usize)>>> = vec![vec![None; plot.w]; lines];
    for y in plot.y.saturating_sub(1)..(plot.y + plot.h).min(frame.canvas.height) {
        for (k, cell) in frame.canvas.row(y)[plot.x..plot.x + plot.w].iter().enumerate() {
            if let Some(i) = owner(cell).filter(|&i| i < lines) {
                let (top, end, n) = held[i][k].unwrap_or((y, y, 0));
                held[i][k] = Some((top.min(y), end.max(y), n + 1));
            }
        }
    }
    // Which lines change places again and again.
    let over: Vec<Vec<bool>> =
        held.iter().map(|a| held.iter().map(|b| changes(a, b) >= OVER).collect()).collect();
    if !over.iter().flatten().any(|&o| o) {
        return false;
    }
    let windows = plot.w + 1 - NEAR;
    let busy = (0..windows).filter(|&from| {
        let restless: Vec<(usize, (f64, f64))> =
            held.iter().enumerate().filter_map(|(i, line)| Some((i, going(&line[from..from + NEAR])?))).collect();
        restless.iter().enumerate().any(|(k, &(i, a))| {
            restless[..k].iter().any(|&(j, b)| {
                let shared = a.1.min(b.1) - a.0.max(b.0);
                over[i][j] && shared >= 0.5 * (a.1 - a.0).min(b.1 - b.0)
            })
        })
    });
    let most = if lines == 2 { TANGLED_TWO } else { TANGLED };
    busy.count() as f64 > most * windows as f64
}

/// The rows a line covers over a few columns, where it goes to and fro in them.
fn going(part: &[Option<(usize, usize, usize)>]) -> Option<(f64, f64)> {
    let seen: Vec<(f64, f64, f64)> =
        part.iter().flatten().map(|&(a, b, n)| (a as f64, b as f64, n as f64)).collect();
    if seen.len() < 3 {
        return None;
    }
    let top = seen.iter().map(|s| s.0).fold(f64::INFINITY, f64::min);
    let end = seen.iter().map(|s| s.1).fold(0.0, f64::max);
    let middle = |s: &(f64, f64, f64)| (s.0 + s.1) / 2.0;
    let across: f64 = seen.windows(2).map(|w| (middle(&w[0]) - middle(&w[1])).abs()).sum();
    let within: f64 = seen.iter().map(|s| s.2 - 1.0).sum();
    (end - top >= 2.0 && across + within > 1.5 * (end - top)).then_some((top, end))
}

fn contrast(a: u8, b: u8) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The colour nearest to `ink` that stands out from `ground` by `least`.
fn lifted(ink: u8, ground: u8, least: f64) -> u8 {
    let light = luminance(ground) > 0.179;
    let (r, g, b) = rgb(ink);
    let far = |c: u8| {
        let (x, y, z) = rgb(c);
        // A colour keeps its hue: how its parts lie to each other counts most.
        let off = |p: u8, q: u8| f64::from(p) - f64::from(q);
        let level = (off(x, r) + off(y, g) + off(z, b)) / 3.0;
        let hue = (off(x, r) - level).powi(2) + (off(y, g) - level).powi(2) + (off(z, b) - level).powi(2);
        level * level + 3.0 * hue
    };
    (16..=255u8)
        .filter(|&c| contrast(c, ground) >= least && (luminance(c) < luminance(ground)) == light)
        .min_by(|&a, &b| far(a).total_cmp(&far(b)))
        .unwrap_or(ink)
}

/// Every tone that writes words or numbers, or that marks a value, made to
/// stand out from what it is on: a name is found by its colour, so its line
/// changes with it. Rules, the ground of a shape and the faint single values
/// behind a line of means stay as quiet as they are.
pub(crate) fn readable(frame: &mut Frame) {
    if frame.surface != Surface::Colour {
        return;
    }
    let theme: Theme = frame.theme;
    let (width, height) = (frame.canvas.width, frame.canvas.height);
    let (ground, panel) = (theme.tone(Tone::Ground), theme.tone(Tone::Panel));
    // The tones that are too faint for what they carry, and what replaces them.
    let mut change: Vec<(Tone, u8)> = Vec::new();
    for y in 0..height {
        for cell in frame.canvas.row(y) {
            let (tone, on) = match cell.role {
                Role::Paint { fg, bg } if fg != bg => (fg, bg),
                Role::Label | Role::Mark => (Tone::Series(cell.series.unwrap_or(0)), Tone::Ground),
                Role::AreaLabel => (Tone::Area, Tone::Ground),
                _ => continue,
            };
            let named = cell.ch.is_alphanumeric() && !matches!(tone, Tone::Rule | Tone::ZeroRule);
            let point = matches!(tone, Tone::Density(_));
            if !(named || point) || !matches!(on, Tone::Ground | Tone::Panel) || change.iter().any(|c| c.0 == tone) {
                continue;
            }
            let worst = if contrast(theme.tone(tone), ground) < contrast(theme.tone(tone), panel) { ground } else { panel };
            // The tones of a scatter keep their order.
            let least = match tone {
                Tone::Density(k) => LEAST * STEP.powi(i32::from(k)),
                _ => LEAST,
            };
            let ink = theme.tone(tone);
            change.push((tone, if contrast(ink, worst) < least { lifted(ink, worst, least) } else { ink }));
        }
    }
    change.retain(|&(tone, ink)| theme.tone(tone) != ink);
    if change.is_empty() {
        return;
    }
    let instead = |tone: Tone| change.iter().find(|c| c.0 == tone).map(|c| Tone::Exact(c.1));
    for y in 0..height {
        for x in 0..width {
            let cell = frame.canvas.get(x, y);
            let role = match cell.role {
                Role::Paint { fg, bg } => {
                    let (new, under) = (instead(fg), instead(bg));
                    if new.is_none() && under.is_none() {
                        continue;
                    }
                    Role::Paint { fg: new.unwrap_or(fg), bg: under.unwrap_or(bg) }
                }
                Role::Label | Role::Mark => match instead(Tone::Series(cell.series.unwrap_or(0))) {
                    Some(fg) => Role::Paint { fg, bg: Tone::Ground },
                    None => continue,
                },
                Role::AreaLabel => match instead(Tone::Area) {
                    Some(fg) => Role::Paint { fg, bg: Tone::Ground },
                    None => continue,
                },
                _ => continue,
            };
            frame.canvas.repaint(x, y, role);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifted_colours_stay_apart() {
        for theme in [Theme::Ember, Theme::Ink, Theme::Paper] {
            let panel = theme.tone(Tone::Panel);
            let inks: Vec<u8> = (0..8).map(|i| lifted(theme.series(i), panel, LEAST)).collect();
            for (i, ink) in inks.iter().enumerate() {
                assert!(!inks[..i].contains(ink), "{theme:?}: {inks:?}");
            }
        }
    }

    #[test]
    fn a_lifted_colour_stands_out_and_keeps_its_hue() {
        for theme in [Theme::Ember, Theme::Ink, Theme::Paper] {
            let panel = theme.tone(Tone::Panel);
            for i in 0..8 {
                for ink in [theme.faint(i), theme.series(i)] {
                    let new = lifted(ink, panel, LEAST);
                    assert!(contrast(new, panel) >= LEAST, "{theme:?} {ink} {new}");
                    if contrast(ink, panel) >= LEAST {
                        assert_eq!(new, ink, "{theme:?}: what is readable stays");
                    }
                }
            }
        }
    }
}
