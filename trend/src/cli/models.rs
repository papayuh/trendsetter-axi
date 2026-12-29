//! Command-line roles for model diagnostics.

use super::{column_index, resolve, width, Args, Drawn, Format};
use crate::chart::{models, Options};
use crate::data::Table;
use crate::error::{Error, Result};
use crate::frame::Surface;
use crate::theme::Theme;

pub(super) fn draw(args: &Args, kind: &str, table: &Table, tty: bool) -> Result<Drawn> {
    let binary = matches!(kind, "roc" | "pr" | "calibration");
    if args.positive_label.is_some() && !binary {
        return Err(Error::new("--positive works with roc, pr and calibration"));
    }
    if args.bins.is_some() && kind != "calibration" {
        return Err(Error::new("--bins is only for calibration among the model charts"));
    }
    if args.by.is_some() || args.facet.is_some() || args.z.is_some() || args.vs.is_some()
        || args.log || args.logx || args.logy || args.index || args.cumulative || args.per.is_some()
    {
        return Err(Error::new("model diagnostics use the specified observations without grouping or axis transforms"));
    }
    let (x_flag, y_flag) = match kind {
        "loss" => ("-x STEP", "-y TRAIN,VALIDATION"),
        _ if binary => ("--score COL", "--label COL"),
        _ => ("--pred COL", "--label COL"),
    };
    let hint = || format!("trend {kind} FILE {x_flag} {y_flag}");
    let x = args.x.as_deref().ok_or_else(|| Error::new(format!("{kind} needs {x_flag}")).hint(hint()))?;
    let x = resolve(table, x_flag, x)?;
    let mut ys = Vec::new();
    for names in &args.y {
        if let Some(y) = column_index(table, names) { ys.push(y); } else {
            for name in names.split(',').map(str::trim) { ys.push(resolve(table, "-y", name)?); }
        }
    }
    if let Some(label) = &args.label { ys.push(resolve(table, "--label", label)?); }
    if ys.len() != if kind == "loss" { 2 } else { 1 } {
        return Err(Error::new(format!("{kind} needs {y_flag}")).hint(hint()));
    }
    let bins = args.bins.unwrap_or(10);
    if !(1..=1000).contains(&bins) {
        return Err(Error::new("calibration accepts 1 to 1000 bins"));
    }
    let ask = models::Ask { x, ys: ys.clone(), bins, positive: args.positive_label.clone() };
    let format = args.format.unwrap_or_else(|| {
        if args.color.unwrap_or_else(|| tty && !args.ascii && std::env::var_os("NO_COLOR").is_none_or(|s| s.is_empty())) {
            Format::Ansi
        } else {
            Format::Text
        }
    });
    let options = Options {
        width: width(args, tty),
        height: args.height,
        title: args.title.clone(),
        theme: args.theme.unwrap_or(Theme::Ember),
        stats: args.stats,
        surface: if matches!(format, Format::Text) { Surface::Plain } else { Surface::Colour },
        ..Options::default()
    };
    let frame = models::render(kind, table, &ask, &options)?;
    Ok(Drawn { frame, format, kind: kind.to_string(), x: Some(x), ys, by: None, own: false })
}
