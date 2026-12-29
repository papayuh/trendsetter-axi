//! Role (and series) to xterm-256 colour. Colour indices only, so 256-colour
//! and true-colour terminals show the same thing.

use crate::canvas::Role;

// These are tuned from screenshots (Apple Terminal). Change them by looking at
// a chart, not by looking at the numbers. The seventh and eighth series colours
// were searched for instead: of the colour cube, within the OKLab lightness of
// the six before them, the two furthest from those, from each other and from
// the ground and panel. In `ink` no more colourful than its six.

/// The colours of one theme.
struct Palette {
    /// The card.
    ground: u8,
    /// Behind the plot.
    panel: u8,
    /// The panel as ink, under a shape that hangs. Apple Terminal paints a
    /// background a little see-through and ink not: this is between the two.
    panel_ink: u8,
    rule: u8,
    zero_rule: u8,
    text: u8,
    /// Lines that are not told apart, beside one that stands out.
    quiet: u8,
    title: u8,
    /// The summary sentence.
    summary: u8,
    /// Series hues in order; later series are `overflow`.
    series: [u8; SERIES_HUES],
    overflow: u8,
    /// The hues again, about halfway to the panel in lightness: single values
    /// behind a line of means.
    faint: [u8; SERIES_HUES],
    faint_overflow: u8,
    /// The hues again, quieter: the lines beside the one that is lit. They have
    /// names and values, so each can be read on the ground and the panel.
    dim: [u8; SERIES_HUES],
    /// The one tone of an area and of histogram columns.
    area: u8,
    /// The bars beside the one that is lit.
    rest: u8,
    /// Annotations.
    mark: u8,
    /// Scatter cells by how many points they hold, fewest first.
    density: &'static [u8; 4],
    light: bool,
}

const EMBER: Palette = Palette {
    ground: 234,
    panel: 235,
    panel_ink: 236,
    rule: 238,
    zero_rule: 244,
    text: 247,
    quiet: 247,
    title: 255,
    summary: 250,
    series: [214, 110, 150, 175, 146, 80, 142, 217],
    overflow: 247,
    faint: [94, 60, 65, 132, 97, 30, 58, 95],
    faint_overflow: 238,
    dim: [172, 69, 71, 139, 104, 37, 106, 174],
    area: 179,
    rest: 137,
    mark: 231,
    density: &DENSITY_DARK,
    light: false,
};

const INK: Palette = Palette {
    ground: 235,
    panel: 236,
    panel_ink: 237,
    rule: 239,
    zero_rule: 245,
    text: 247,
    quiet: 247,
    title: 253,
    summary: 250,
    series: [253, 110, 180, 108, 176, 174, 151, 182],
    overflow: 247,
    faint: [243, 60, 94, 65, 96, 131, 66, 95],
    faint_overflow: 238,
    dim: [247, 74, 173, 71, 140, 174, 72, 175],
    area: 248,
    rest: 247,
    mark: 215,
    density: &DENSITY_QUIET,
    light: false,
};

const PAPER: Palette = Palette {
    ground: 255,
    panel: 254,
    panel_ink: 253,
    rule: 251,
    zero_rule: 245,
    text: 241,
    quiet: 241,
    title: 235,
    summary: 238,
    series: [236, 124, 25, 94, 92, 23, 22, 126],
    overflow: 241,
    faint: [245, 174, 110, 178, 140, 73, 108, 111],
    faint_overflow: 251,
    dim: [240, 125, 26, 94, 93, 24, 58, 127],
    area: 25,
    rest: 25,
    mark: 124,
    density: &DENSITY_LIGHT,
    light: true,
};

/// Heatmap ramps, low to high: one colour for each step of the scale. The
/// sequential ramp rises in lightness on a dark ground (dark red through red
/// and orange to pale yellow) and falls on a light one.
pub const HEAT_DARK: [u8; 9] = [52, 88, 124, 160, 202, 208, 214, 220, 228];
pub const HEAT_LIGHT: [u8; 9] = [230, 222, 214, 208, 202, 160, 124, 88, 52];
/// Scatter cells by how many points they hold, fewest first: more points
/// stand out more from the ground.
pub const DENSITY_DARK: [u8; 4] = [172, 208, 214, 220];
pub const DENSITY_LIGHT: [u8; 4] = [94, 124, 88, 52];
/// The quiet theme's: greys, dim to white.
pub const DENSITY_QUIET: [u8; 4] = [247, 250, 253, 231];
/// For values of both signs: nine steps of blue, a neutral middle for zero,
/// and the nine of the sequential ramp.
pub const DIVERGING_DARK: [u8; 19] = [
    195, 87, 45, 39, 33, 27, 21, 19, 17, 236, 52, 88, 124, 160, 202, 208, 214, 220, 228,
];
pub const DIVERGING_LIGHT: [u8; 19] = [
    17, 18, 19, 21, 27, 69, 111, 153, 195, 254, 230, 222, 214, 208, 202, 160, 124, 88, 52,
];

/// How many series have their own hue; the rest are grey.
pub const SERIES_HUES: usize = 8;

/// A colour a theme decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// The card.
    Ground,
    /// Behind the plot.
    Panel,
    /// The panel drawn as ink.
    PanelInk,
    Rule,
    ZeroRule,
    /// Quiet text: subtitle, ticks, notes.
    Text,
    /// The series drawn in one tone beside the one that stands out.
    Quiet,
    Title,
    /// The summary sentence.
    Summary,
    /// A series' stroke; past the hues it is the overflow grey.
    Series(usize),
    /// A single value of a series whose line shows means.
    Faint(usize),
    /// A line beside the one that is lit: its own hue, quieter.
    Dim(usize),
    /// A lone series' area and its label, and histogram columns.
    Area,
    /// Bars and columns beside the one that is lit: quieter, so that the eye
    /// goes to that one first.
    Rest,
    /// Annotations.
    Mark,
    /// Level on the heat ramp; `true` is the diverging one.
    Heat(u8, bool),
    Density(u8),
    /// One colour whatever the theme says: a tone lifted off its ground.
    Exact(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    /// Dark and warm.
    Ember,
    /// Dark and quiet.
    Ink,
    /// Light.
    Paper,
}

/// `None` means the terminal's default colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    pub fg: Option<u8>,
    pub bg: Option<u8>,
    pub bold: bool,
}

impl Theme {
    fn palette(self) -> &'static Palette {
        match self {
            Theme::Ember => &EMBER,
            Theme::Ink => &INK,
            Theme::Paper => &PAPER,
        }
    }

    /// Whether the ground is light.
    pub fn light(self) -> bool {
        self.palette().light
    }

    pub fn series(self, index: usize) -> u8 {
        let palette = self.palette();
        palette
            .series
            .get(index)
            .copied()
            .unwrap_or(palette.overflow)
    }

    pub fn faint(self, index: usize) -> u8 {
        let palette = self.palette();
        palette
            .faint
            .get(index)
            .copied()
            .unwrap_or(palette.faint_overflow)
    }

    /// The ramp colour nearest `level`, 0 to 255.
    pub fn heat(self, level: u8, diverging: bool) -> u8 {
        let ramp: &[u8] = match (self.light(), diverging) {
            (false, false) => &HEAT_DARK,
            (true, false) => &HEAT_LIGHT,
            (false, true) => &DIVERGING_DARK,
            (true, true) => &DIVERGING_LIGHT,
        };
        ramp[(usize::from(level) * (ramp.len() - 1) + 127) / 255]
    }

    pub fn tone(self, tone: Tone) -> u8 {
        let palette = self.palette();
        match tone {
            Tone::Ground => palette.ground,
            Tone::Panel => palette.panel,
            Tone::PanelInk => palette.panel_ink,
            Tone::Rule => palette.rule,
            Tone::ZeroRule => palette.zero_rule,
            Tone::Text => palette.text,
            Tone::Quiet => palette.quiet,
            Tone::Title => palette.title,
            Tone::Summary => palette.summary,
            Tone::Series(s) => self.series(s),
            Tone::Faint(s) => self.faint(s),
            Tone::Dim(s) => palette.dim.get(s).copied().unwrap_or(palette.quiet),
            Tone::Area => palette.area,
            Tone::Rest => palette.rest,
            Tone::Mark => palette.mark,
            Tone::Heat(level, diverging) => self.heat(level, diverging),
            Tone::Density(tone) => {
                let ramp = palette.density;
                ramp[usize::from(tone).min(ramp.len() - 1)]
            }
            Tone::Exact(index) => index,
        }
    }

    pub fn style(self, role: Role, series: Option<usize>) -> Style {
        let fg = |tone| Style {
            fg: Some(self.tone(tone)),
            ..Style::default()
        };
        match role {
            Role::Empty => Style::default(),
            Role::Title => Style {
                bold: true,
                ..Style::default()
            },
            Role::Subtitle
            | Role::TickLabel
            | Role::XTick
            | Role::Note => fg(Tone::Text),
            Role::Summary => fg(Tone::Summary),
            Role::MarkLabel => fg(Tone::Mark),
            // The leader is quiet beside its label, so that it does not read as
            // data. Over paint it is a `Paint` cell instead.
            Role::MarkLine => fg(Tone::Text),
            Role::Density(tone) => fg(Tone::Density(tone)),
            Role::Rule => fg(Tone::Rule),
            Role::ZeroRule => fg(Tone::ZeroRule),
            Role::Mark | Role::Label => fg(Tone::Series(series.unwrap_or(0))),
            Role::AreaLabel => fg(Tone::Area),
            Role::Paint { fg, bg } => Style {
                fg: Some(self.tone(fg)),
                bg: Some(self.tone(bg)),
                bold: false,
            },
            // The series of a heat cell is 1 on the diverging ramp. Digits
            // are black on a light colour and white on a dark one.
            Role::HeatCell(level) => {
                let bg = self.heat(level, series == Some(1));
                Style {
                    fg: Some(if luminance(bg) > 0.179 { 16 } else { 231 }),
                    bg: Some(bg),
                    bold: false,
                }
            }
        }
    }
}

/// Relative luminance, 0 for black to 1 for white.
pub fn luminance(index: u8) -> f64 {
    let linear = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = rgb(index);
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/// The standard xterm-256 RGB value of a colour index.
pub fn rgb(index: u8) -> (u8, u8, u8) {
    const BASE: [(u8, u8, u8); 16] = [
        (0, 0, 0),
        (205, 0, 0),
        (0, 205, 0),
        (205, 205, 0),
        (0, 0, 238),
        (205, 0, 205),
        (0, 205, 205),
        (229, 229, 229),
        (127, 127, 127),
        (255, 0, 0),
        (0, 255, 0),
        (255, 255, 0),
        (92, 92, 255),
        (255, 0, 255),
        (0, 255, 255),
        (255, 255, 255),
    ];
    const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];
    match index {
        0..=15 => BASE[usize::from(index)],
        16..=231 => {
            let i = usize::from(index - 16);
            (CUBE[i / 36], CUBE[i / 6 % 6], CUBE[i % 6])
        }
        _ => {
            let v = 8 + 10 * (index - 232);
            (v, v, v)
        }
    }
}

#[cfg(test)]
mod ramp_tests {
    use super::*;

    /// OKLab lightness, a and b.
    fn oklab(index: u8) -> (f64, f64, f64) {
        let linear = |c: u8| {
            let c = f64::from(c) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        let (r, g, b) = rgb(index);
        let (r, g, b) = (linear(r), linear(g), linear(b));
        let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
        let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
        let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
        let light = 0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s;
        let a = 1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s;
        let b = 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s;
        (light, a, b)
    }

    /// OKLab lightness, and the OKLCH hue in degrees.
    fn oklch(index: u8) -> (f64, f64) {
        let (light, a, b) = oklab(index);
        (light, b.atan2(a).to_degrees())
    }

    #[test]
    fn all_series_colours_of_a_theme_can_be_told_apart() {
        let apart = |a: u8, b: u8| {
            let (p, q) = (oklab(a), oklab(b));
            ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2) + (p.2 - q.2).powi(2)).sqrt()
        };
        let closest = |colours: &[u8]| {
            let pairs = (0..colours.len()).flat_map(|i| (0..i).map(move |j| (i, j)));
            pairs.map(|(i, j)| apart(colours[i], colours[j])).fold(f64::INFINITY, f64::min)
        };
        for theme in [Theme::Ember, Theme::Ink, Theme::Paper] {
            let all: Vec<u8> = (0..SERIES_HUES).map(|i| theme.series(i)).collect();
            assert_eq!(all.len(), 8);
            let least = closest(&all[..6]).min(0.06);
            assert!(closest(&all) >= least, "{theme:?}: {} < {least}", closest(&all));
        }
    }

    /// Lines, labels, words, bars and dots: whatever a reader has to see to know
    /// what the chart says. Rules of the grid and single values behind a line of
    /// means are not among them.
    #[test]
    fn whatever_carries_meaning_can_be_read_on_both_backgrounds() {
        let contrast = |a: u8, b: u8| {
            let (a, b) = (luminance(a), luminance(b));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        for theme in [Theme::Ember, Theme::Ink, Theme::Paper] {
            let each = (0..=SERIES_HUES).flat_map(|i| [Tone::Series(i), Tone::Dim(i)]);
            let shades = (0..4).map(Tone::Density);
            let words = [Tone::Text, Tone::Quiet, Tone::Title, Tone::Summary, Tone::Area, Tone::Rest, Tone::Mark];
            for tone in each.chain(shades).chain(words) {
                for ground in [Tone::Ground, Tone::Panel] {
                    let found = contrast(theme.tone(tone), theme.tone(ground));
                    assert!(found >= 4.5, "{theme:?}: {tone:?} on {ground:?} is {found:.2} to 1");
                }
            }
            // The lit line stands out from those beside it.
            let lit = contrast(theme.series(0), theme.tone(Tone::Panel));
            for i in 1..SERIES_HUES {
                let beside = contrast(theme.tone(Tone::Dim(i)), theme.tone(Tone::Panel));
                assert!(lit >= 1.35 * beside, "{theme:?}: {i}: {lit:.2} beside {beside:.2}");
            }
        }
    }

    #[test]
    fn sequential_ramps_step_evenly_in_lightness_one_way() {
        for (ramp, sign) in [(&HEAT_DARK[..], 1.0), (&HEAT_LIGHT[..], -1.0)] {
            for w in ramp.windows(2) {
                let step = (oklch(w[1]).0 - oklch(w[0]).0) * sign;
                assert!(step >= 0.04, "{w:?}: {step}");
            }
        }
    }

    /// How often the hue changes direction, from the first coloured tone on.
    fn hue_turns(ramp: &[u8]) -> usize {
        let grey = |&c: &u8| {
            let (r, g, b) = rgb(c);
            r == g && g == b
        };
        let hues: Vec<f64> = ramp.iter().skip_while(|c| grey(c)).map(|&c| oklch(c).1).collect();
        let ways: Vec<bool> = hues
            .windows(2)
            // One hue at several lightnesses is no move.
            .filter(|w| (w[0] - w[1]).abs() > 0.5)
            .map(|w| w[1] > w[0])
            .collect();
        ways.windows(2).filter(|w| w[0] != w[1]).count()
    }

    #[test]
    fn ramps_move_hue_one_way() {
        for ramp in [&HEAT_DARK[..], &HEAT_LIGHT[..]] {
            assert_eq!(hue_turns(ramp), 0, "{ramp:?}");
        }
        // Four scatter tones have less room: one turn.
        for ramp in [&DENSITY_DARK, &DENSITY_LIGHT] {
            assert!(hue_turns(ramp) <= 1, "{ramp:?}");
        }
    }

    #[test]
    fn heat_cells_stand_off_the_ground_and_stay_legible() {
        assert!(oklch(HEAT_DARK[0]).0 > oklch(Theme::Ember.tone(Tone::Ground)).0);
        assert!(oklch(HEAT_DARK[0]).0 > oklch(Theme::Ink.tone(Tone::Ground)).0 - 1e-9);
        // The darkest cell on paper has light digits.
        let top = Theme::Paper.style(Role::HeatCell(255), Some(0));
        assert_eq!((top.bg, top.fg), (Some(52), Some(231)));
    }

    #[test]
    fn density_tones_gain_contrast() {
        let of = |ramp: &[u8]| ramp.iter().map(|&c| luminance(c)).collect::<Vec<_>>();
        assert!(of(&DENSITY_DARK).windows(2).all(|w| w[0] < w[1]));
        assert!(of(&DENSITY_QUIET).windows(2).all(|w| w[0] < w[1]));
        assert!(of(&DENSITY_LIGHT).windows(2).all(|w| w[0] > w[1]));
    }

    #[test]
    fn sequential_ramps_stay_red_orange_and_yellow() {
        for &c in HEAT_DARK.iter().chain(&HEAT_LIGHT) {
            let (r, g, b) = rgb(c);
            assert!(r >= g && g >= b, "{c}");
        }
    }

    #[test]
    fn diverging_ramps_leave_the_middle_one_way_on_each_side() {
        for (ramp, sign) in [(&DIVERGING_DARK, 1.0), (&DIVERGING_LIGHT, -1.0)] {
            let middle = ramp.len() / 2;
            assert_eq!(ramp[middle + 1..], *if sign > 0.0 { &HEAT_DARK } else { &HEAT_LIGHT });
            let below: Vec<u8> = ramp[..middle].iter().rev().copied().collect();
            for w in below.windows(2) {
                let step = (oklch(w[1]).0 - oklch(w[0]).0) * sign;
                assert!(step >= 0.02, "{w:?}: {step}");
            }
        }
    }
}
