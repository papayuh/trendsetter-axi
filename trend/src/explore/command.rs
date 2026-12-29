//! The `trend` command that draws what is on the screen.

use super::super::{Args, Format};
use crate::chart::bar::Cycle;
use crate::chart::{Better, End, Style};
use crate::theme::Theme;

/// A word as a shell reads it back.
pub fn shell(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_./:,+@%-".contains(c);
    // `=` starts a word of its own meaning in zsh only at the front.
    let safe = |(i, c): (usize, char)| plain(c) || i > 0 && c == '=';
    if !word.is_empty() && word.char_indices().all(safe) {
        return word.to_string();
    }
    format!("'{}'", word.replace('\'', "'\\''"))
}

/// The words after `trend`.
pub fn words(args: &Args) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    out.extend(args.kind.clone());
    out.extend(args.file.as_ref().map(|f| match f.starts_with('-') && f != "-" {
        true => format!("./{f}"),
        false => f.clone(),
    }));
    let mut give = |flag: &str, value: &str| match value.starts_with('-') {
        true if flag.starts_with("--") || flag.len() == 2 => out.push(format!("{flag}={value}")),
        _ => out.extend([flag.to_string(), value.to_string()]),
    };
    let mut text = |flag: &str, value: &Option<String>| {
        if let Some(value) = value {
            give(flag, value);
        }
    };
    let number = |n: Option<usize>| n.map(|n| n.to_string());
    text("-x", &args.x);
    for y in &args.y {
        text("-y", &Some(y.clone()));
    }
    text("-z", &args.z);
    text("--by", &args.by);
    text("--facet", &args.facet);
    text("--time", &args.time);
    text("--label", &args.label);
    text("--positive", &args.positive_label);
    for spec in &args.wheres {
        text("--where", &Some(spec.clone()));
    }
    for code in &args.na {
        text("--na", &Some(code.clone()));
    }
    text("--from", &args.from);
    text("--to", &args.to);
    text("--last", &number(args.last));
    text("--per", &args.per.map(|p| p.name().to_string()));
    text("--per", &args.cycle.map(|c| match c {
        Cycle::Weekday => "weekday".to_string(),
        Cycle::Hour => "hour".to_string(),
    }));
    text("--bins", &number(args.bins));
    text("--top", &number(args.top));
    text("--order", &args.order);
    text("--target", &args.target);
    text("--due", &args.due);
    text("--since", &args.since);
    text("--vs", &args.vs);
    if args.own_marks {
        text("--mark", &Some("auto".to_string()));
    }
    for mark in &args.mark {
        text("--mark", &Some(mark.clone()));
    }
    text("--lead", &args.lead.map(|e| match e {
        End::Highest => "highest".to_string(),
        End::Lowest => "lowest".to_string(),
    }));
    text("--better", &args.better.map(|b| match b {
        Better::Higher => "higher".to_string(),
        Better::Lower => "lower".to_string(),
    }));
    text("--title", &args.title);
    text("--unit", &match (&args.unit, &args.unit_tail) {
        (Some(unit), Some(tail)) => Some(format!("{unit}{tail}")),
        (unit, _) => unit.clone(),
    });
    text("--tz", &args.tz);
    text("--turn", &args.turn.map(crate::num::full));
    text("--width", &number(args.width));
    text("--height", &number(args.height));
    text("--style", &args.style.and_then(|s| match s {
        Style::Area => Some("area".to_string()),
        Style::Stroke => Some("stroke".to_string()),
        Style::Block => Some("block".to_string()),
        Style::Auto => None,
    }));
    text("--theme", &args.theme.map(|t| match t {
        Theme::Ember => "ember".to_string(),
        Theme::Ink => "ink".to_string(),
        Theme::Paper => "paper".to_string(),
    }));
    text("--color", &args.color.map(|c| if c { "always" } else { "never" }.to_string()));
    text("--format", &args.format.map(|f| match f {
        Format::Text => "text".to_string(),
        Format::Ansi => "ansi".to_string(),
        Format::Runs => "runs".to_string(),
        Format::Live => "live".to_string(),
    }));
    let switches = [
        ("--log", args.log),
        ("--logx", args.logx),
        ("--logy", args.logy),
        ("--linear", args.linear),
        ("--even", args.even),
        ("--bars", args.bars),
        ("--levels", args.levels),
        ("--gap", args.gap),
        ("--no-gap", args.no_gap),
        ("--index", args.index),
        ("--fine", args.fine),
        ("--free", args.free),
        ("--stats", args.stats),
        ("--stats-only", args.stats_only),
        ("--sort", args.sort),
        ("--as-is", args.as_is),
        ("--share", args.share),
        ("--sum", args.sum),
        ("--mean", args.mean),
        ("--ci", args.ci),
        ("--no-summary", args.no_summary),
        ("--overlay", args.overlay),
        ("--raw", args.raw),
        ("--auto", args.auto),
        ("--ascii", args.ascii),
        ("--cumulative", args.cumulative),
    ];
    out.extend(switches.iter().filter(|s| s.1).map(|s| s.0.to_string()));
    out
}

pub fn line(args: &Args) -> String {
    let words: Vec<String> = words(args).iter().map(|w| shell(w)).collect();
    format!("trend {}", words.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every flag that `trend` knows comes back out of the command as it went
    /// in: a new one that is forgotten here fails this test.
    #[test]
    fn a_command_reads_back_as_it_was() {
        let back = |given: &[&str]| {
            let given: Vec<String> = given.iter().map(|s| s.to_string()).collect();
            let args = super::super::super::parse_args(&given).unwrap();
            let again = super::super::super::parse_args(&words(&args)).unwrap();
            assert_eq!(format!("{args:?}"), format!("{again:?}"));
        };
        let valued = [
            ("-x", "a b"), ("-y", "c,d"), ("-y", "-5*a"), ("-z", "v"), ("--by", "it's"), ("--facet", "f"),
            ("--score", "s"), ("--pred", "p"), ("--label", "n"), ("--positive", "yes"), ("--where", "a>=5"), ("--where", "b!=x"), ("--from", "-3"), ("--to", "2026-01-01"),
            ("--last", "5"), ("--per", "week"), ("--per", "hour"), ("--bins", "9"), ("--top", "4"), ("--order", "b,a c"),
            ("--target", "-1"), ("--due", "2027-01-01"), ("--since", "2020"), ("--vs", "o.csv"),
            ("--mark", "max"), ("--mark", "auto"), ("--time", "t"), ("--mark", "none"), ("--lead", "lowest"), ("--better", "higher"),
            ("--title", "-- $x `y`"), ("--unit", "ms"), ("--unit", "%of rows"), ("--tz", "-06:00"),
            ("--turn", "-20.5"), ("--width", "90"), ("--height", "30"), ("--style", "area"), ("--theme", "paper"),
            ("--color", "always"), ("--format", "text"), ("--na", "-999"), ("--na", "?"),
        ];
        for (flag, value) in valued {
            back(&["line", "f.csv", flag, value]);
        }
        let switches = [
            "--log", "--logx", "--logy", "--linear", "--even", "--bars", "--levels", "--gap", "--no-gap",
            "--index", "--fine", "--free", "--stats", "--stats-only", "--sort", "--as-is", "--share", "--sum", "--mean", "--ci",
            "--no-summary", "--overlay", "--raw", "--auto", "--ascii", "--cumulative",
        ];
        for flag in switches {
            back(&["f.csv", flag]);
        }
        // Saving a file is a side effect, not part of reconstructing a view.
        let not_drawn = ["-w", "-h", "--help", "--version", "--", "--follow", "--every", "--out"];
        for flag in super::super::super::FLAGS {
            let known = valued.iter().any(|v| v.0 == flag) || switches.contains(&flag);
            assert!(known || not_drawn.contains(&flag), "{flag} is not in the command explore copies");
        }
    }

    #[test]
    fn words_a_shell_would_change_are_quoted() {
        assert_eq!(shell("a.csv"), "a.csv");
        assert_eq!(shell("status=ok"), "status=ok");
        assert_eq!(shell("a>=5"), "'a>=5'");
        assert_eq!(shell("it's"), "'it'\\''s'");
        assert_eq!(shell(""), "''");
        for odd in ["$HOME", "a*", "`x`", "~", "a!b", "#", "é t", "a\\b", "=ls"] {
            assert!(shell(odd).starts_with('\''), "{odd}");
        }
    }
}
