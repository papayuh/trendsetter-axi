//! `--order A,B,C`: which groups go first, checked against the names there are.

use super::*;
use crate::chart::bar::name_of;

/// Kinds with a row or a panel per name that can keep the file's order.
pub(super) const KINDS: [&str; 7] = ["bar", "hist", "box", "violin", "ridge", "swarm", "ecdf"];

/// The distinct names of the groups a chart will have, as it writes them.
fn names(
    table: &Table,
    kind: &str,
    (x, ys, z): (Option<usize>, &[usize], Option<usize>),
    split: [Option<usize>; 2],
) -> Vec<String> {
    let text = |c: &usize| table.columns[*c].kind != Kind::Number;
    let mut columns: Vec<usize> = match kind {
        "heat" => heat_spec(table, x, ys, z).ok().map(|s| s.y).or(ys.first().copied()).into_iter().collect(),
        // Its x is a number, or a name that gives each group.
        "scatter" => split.into_iter().flatten().collect(),
        _ => split.into_iter().flatten().chain(x).chain(ys.iter().copied().filter(text)).collect(),
    };
    let mut found: Vec<String> = Vec::new();
    if columns.is_empty() && !matches!(kind, "heat" | "scatter") {
        match ys.len() {
            0 | 1 if kind != "hist" => columns.extend(bar_name(table, None, ys)),
            0 | 1 => {}
            _ => found.extend(ys.iter().map(|&y| table.columns[y].name.clone())),
        }
    }
    let mut seen: std::collections::HashSet<String> = found.iter().cloned().collect();
    for column in columns {
        for row in 0..table.row_count {
            let name = name_of(&table.columns[column], row);
            if !seen.contains(&name) {
                seen.insert(name.clone());
                found.push(name);
            }
        }
    }
    found
}

/// The names of `--order`, as they are in the data. A name may hold a comma.
pub(super) fn listed(
    args: &Args,
    table: &Table,
    kind: &str,
    columns: (Option<usize>, &[usize], Option<usize>),
    split: [Option<usize>; 2],
) -> Result<Vec<String>> {
    let Some(text) = &args.order else {
        if args.as_is && KINDS.contains(&kind) && kind != "bar" && names(table, kind, columns, split).is_empty() {
            return Err(Error::new("--as-is keeps groups as in the file, and this chart has none").hint("add --by COL"));
        }
        return Ok(Vec::new());
    };
    if !KINDS.contains(&kind) && !matches!(kind, "heat" | "scatter") {
        return Err(Error::new(format!("--order does not work with {kind}"))
            .hint(format!("it works with {}, heat and scatter", KINDS.join(", "))));
    }
    if args.sort {
        return Err(Error::new("--order and --sort cannot be used together").hint("drop one"));
    }
    if args.per.is_some() || args.cycle.is_some() {
        return Err(Error::new("--order does not apply: periods stay in time order").hint("drop --order"));
    }
    let names = names(table, kind, columns, split);
    if names.is_empty() {
        return Err(Error::new("--order puts groups in order, and this chart has none").hint("add --by COL"));
    }
    let fold = |s: &str| s.trim().to_lowercase();
    let find = |wanted: &str| {
        let exact = names.iter().find(|n| *n == wanted.trim());
        exact.or_else(|| names.iter().find(|n| fold(n) == fold(wanted))).cloned()
    };
    let pieces: Vec<&str> = text.split(',').collect();
    let mut order: Vec<String> = Vec::new();
    let mut at = 0;
    while at < pieces.len() {
        if pieces[at].trim().is_empty() {
            at += 1;
            continue;
        }
        let longest = (at + 1..=pieces.len()).rev().find_map(|to| Some((to, find(&pieces[at..to].join(","))?)));
        let Some((to, name)) = longest else {
            let wanted = pieces[at].trim();
            let mut some: Vec<&str> = names.iter().take(20).map(String::as_str).collect();
            let more = format!("and {} more", names.len().saturating_sub(20));
            if names.len() > 20 {
                some.push(&more);
            }
            let mut e = Error::new(format!("--order: no group is called '{wanted}'"))
                .hint(format!("groups here: {}", some.join(", ")));
            if let Some((near, _)) = nearest(wanted, names.iter().map(String::as_str)).filter(|n| n.1 <= (wanted.chars().count() / 3).max(1)) {
                e = e.hint(format!("did you mean {}?", quote_arg(near)));
            }
            return Err(e);
        };
        if !order.contains(&name) {
            order.push(name);
        }
        at = to;
    }
    Ok(order)
}

/// What `--ci` does not go with, said before anything is drawn.
pub(super) fn intervals_fit(args: &Args, kind: &str, split: bool, values: usize) -> Result<()> {
    if !matches!(kind, "bar" | "line") {
        return Err(Error::new(format!("--ci works with means as bars or lines, not with {kind}"))
            .hint("use trend bar --mean --ci, or trend line --ci"));
    }
    let bar = kind == "bar";
    let clash = [
        ("--sum", args.sum), ("--per", args.per.is_some()), ("--cycle", args.cycle.is_some()),
        ("--vs", args.vs.is_some()), ("--facet", args.facet.is_some()), ("--share", args.share),
        ("--index", args.index), ("--since", args.since.is_some()), ("--cumulative", args.cumulative),
        ("--gap", args.gap), ("--by", bar && split), ("--target", bar && args.target.is_some()),
    ];
    if let Some((flag, _)) = clash.iter().find(|c| c.1) {
        return Err(Error::new(format!("--ci and {flag} cannot be used together on a {kind}")).hint(format!("drop {flag}")));
    }
    if bar && values > 1 {
        return Err(Error::new(format!("--ci takes one y column on bars, got {values}")).hint("pass one: -y COL"));
    }
    Ok(())
}
