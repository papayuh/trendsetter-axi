//! The command line of the kinds in [`crate::chart::forms`]: their columns,
//! the flags they take, and the printed chart.

use super::*;
use crate::chart::forms::{self, Ask};

/// Flags that ask something of another kind. They are refused by name: a
/// chart that quietly ignores one would answer another question.
fn refuse_foreign(args: &Args, kind: &str) -> Result<()> {
    let logs = matches!(kind, "density" | "candle");
    let raw_numeric = matches!(kind, "fit" | "qq" | "overview");
    let foreign = [
        ("--facet", args.facet.is_some()), ("--free", args.free), ("--log", args.log && !logs),
        ("--logx", args.logx && kind != "density"), ("--logy", args.logy && !logs), ("--bars", args.bars), ("--levels", args.levels), ("--label", args.label.is_some()),
        ("--gap", args.gap), ("--turn", args.turn.is_some() && kind != "surface"), ("--style", args.style.is_some()), ("--bins", args.bins.is_some()),
        ("--per", args.per.is_some() || args.cycle.is_some()), ("--share", args.share),
        ("--target", args.target.is_some()), ("--due", args.due.is_some()), ("--index", args.index),
        ("--since", args.since.is_some()), ("--auto", args.auto), ("--mark", !args.mark.is_empty() || args.own_marks), ("--vs", args.vs.is_some()),
        ("--cumulative", args.cumulative), ("--sort", args.sort), ("--order", args.order.is_some()), ("--ci", args.ci), ("--even", args.even),
        ("--sum", args.sum && raw_numeric), ("--mean", args.mean && raw_numeric),
        ("--overlay", args.overlay && raw_numeric), ("--top", args.top.is_some() && raw_numeric && kind != "overview"),
        ("--unit", args.unit.is_some() && kind == "overview"),
    ];
    match foreign.iter().find(|f| f.1) {
        Some((flag, _)) => Err(Error::new(format!("{flag} does not work with {kind}")).hint(format!("drop {flag}"))),
        None => Ok(()),
    }
}

/// Every column named by `-y a,b` or by several `-y`, as often as it is named.
fn all_of(table: &Table, given: &[String]) -> Result<Vec<usize>> {
    let mut found = Vec::new();
    for text in given {
        // A name may hold a comma of its own.
        if let Some(whole) = column_index(table, text) {
            found.push(whole);
            continue;
        }
        for name in text.split(',').map(str::trim).filter(|n| !n.is_empty()) {
            found.push(resolve(table, "-y", name)?);
        }
    }
    Ok(found)
}

/// Whether a file was passed with nothing that asks for a chart of another
/// kind: all of it is shown where its columns do not say which chart to draw.
pub(super) fn alone(args: &Args) -> bool {
    let columns = args.x.is_some() || !args.y.is_empty() || args.z.is_some() || args.by.is_some();
    !columns && !args.as_is && !args.no_gap && !args.fine && !args.raw && refuse_foreign(args, "overview").is_ok()
}

pub(super) fn draw(
    args: &Args,
    kind: &str,
    table: &Table,
    (zone, zone_name): (Zone, Option<String>),
    stdout_is_terminal: bool,
) -> Result<Drawn> {
    refuse_foreign(args, kind)?;
    if args.sum && args.mean {
        return Err(Error::new("--sum and --mean cannot be used together").hint("drop one"));
    }
    let mut ys = all_of(table, &args.y)?;
    // The other kinds draw a column once; pairs says that it was named twice.
    if kind != "pairs" {
        let mut seen = std::collections::HashSet::new();
        ys.retain(|c| seen.insert(*c));
    }
    let one = |flag: &str, name: &Option<String>| name.as_deref().map(|n| resolve(table, flag, n)).transpose();
    let ask = Ask {
        x: one("-x", &args.x)?,
        ys,
        z: one("-z", &args.z)?,
        by: one("--by", &args.by)?,
        ascii: args.ascii,
        turn: args.turn,
    };
    let format = args.format.unwrap_or_else(|| {
        let bare = || std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty());
        match args.color.unwrap_or_else(|| !args.ascii && stdout_is_terminal && bare()) {
            true => Format::Ansi,
            false => Format::Text,
        }
    });
    let options = Options {
        surface: match format == Format::Text && args.color != Some(true) && args.out.is_none() {
            true => Surface::Plain,
            false => Surface::Colour,
        },
        width: width(args, stdout_is_terminal),
        height: args.height,
        title: args.title.clone(),
        unit: args.unit.clone(),
        zone,
        log: args.log,
        logx: args.logx,
        logy: args.logy,
        theme: args.theme.unwrap_or(Theme::Ember),
        top: args.top,
        ascii: args.ascii,
        stats: args.stats,
        live: args.follow && stdout_is_terminal,
        summary: !args.no_summary,
        lead: args.lead,
        better: args.better,
        combine: match (args.sum, args.mean) {
            (true, _) => Combine::Sum,
            (_, true) => Combine::Mean,
            _ => Combine::Auto,
        },
        ..Options::default()
    };
    let mut frame = forms::render(kind, table, &ask, &options)?;
    if let Some(zone) = zone_name.filter(|_| matches!(kind, "calendar" | "candle" | "bump")) {
        frame.name_zone(&zone);
    }
    Ok(Drawn { frame, format, kind: kind.to_string(), x: ask.x, ys: forms::values(kind, table, &ask, &options), by: ask.by, own: true })
}
