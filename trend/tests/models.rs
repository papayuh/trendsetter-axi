use std::io::Write;
use std::process::{Command, Stdio};

const PREDS: &str = "actual,pred,score\n0,0,.1\n0,0,.4\n1,1,.8\n1,0,.4\n0,1,.7\n1,1,.9\n";

fn trend(kind: &str, flags: &[&str], csv: &str) -> (bool, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_trend"))
        .args([kind, "-"]).args(flags)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    cmd.stdin.take().unwrap().write_all(csv.as_bytes()).unwrap();
    let out = cmd.wait_with_output().unwrap();
    let text = if out.status.success() { out.stdout } else { out.stderr };
    (out.status.success(), String::from_utf8(text).unwrap())
}

fn value(text: &str, name: &str) -> f64 {
    let token = text.split_whitespace().find_map(|s| s.strip_prefix(name)).unwrap_or_else(|| panic!("no {name}: {text}"));
    token.parse().unwrap()
}

#[test]
fn binary_curves_use_one_threshold_per_tie() {
    let args = ["--score", "score", "--label", "actual", "--stats-only"];
    for (kind, name, expected) in [("roc", "auc=", 5.0 / 6.0), ("pr", "average_precision=", 13.0 / 15.0)] {
        let (ok, text) = trend(kind, &args, PREDS);
        assert!(ok, "{text}");
        assert!((value(&text, name) - expected).abs() < 1e-12, "{text}");
        assert_eq!(text.matches("threshold=0.4 ").count(), 1, "{text}");
    }
    let (ok, text) = trend("roc", &args, "actual,score\n1,.1\n1,.8\n");
    assert!(!ok && text.contains("negative label"), "{text}");
}

#[test]
fn model_rows_report_counts_probabilities_and_residual_errors() {
    let (ok, text) = trend("confusion", &["--pred", "pred", "--label", "actual", "--stats-only"], PREDS);
    assert!(ok, "{text}");
    assert!((value(&text, "accuracy=") - 2.0 / 3.0).abs() < 1e-12);
    assert!(text.contains("actual=\"1\" predicted=\"0\" count=1"), "{text}");

    let (ok, text) = trend("calibration", &["--score", "score", "--label", "actual", "--stats-only", "--bins", "4"], PREDS);
    assert!(ok, "{text}");
    assert!((value(&text, "brier=") - 1.07 / 6.0).abs() < 1e-12);
    assert!(text.contains("bin=1 n=2 mean_probability=0.4 fraction_positive=0.5"), "{text}");

    let (ok, text) = trend("residuals", &["--pred", "pred", "--label", "actual", "--stats-only"], "pred,actual\n10,11\n20,18\n30,34\n40,\n");
    assert!(ok, "{text}");
    assert!((value(&text, "rmse=") - 7.0_f64.sqrt()).abs() < 1e-12);
    assert!((value(&text, "mae=") - 7.0 / 3.0).abs() < 1e-12);
}

#[test]
fn loss_marks_validation_low_and_tells_when_training_and_validation_diverge() {
    let (ok, text) = trend("loss", &["-x", "step", "-y", "train,val", "--stats"], "step,train,val\n4,.3,.7\n1,1.5,1.8\n2,.5,.6\n3,.4,.6\n");
    assert!(ok, "{text}");
    assert_eq!(value(&text, "best_step="), 2.0);
    assert!(text.contains("validation rose as training fell"), "{text}");
    assert!(text.matches('◆').count() > 1, "{text}");
}
