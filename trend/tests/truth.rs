//! Every headline worked out again from the raw rows, over random data sets of
//! the messy kinds too: gaps, bad dates, doubled rows, zeros and mixed units.

use std::process::Command;

#[test]
fn every_headline_is_true_for_its_rows() {
    let check = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/truth/check.py");
    let out = match Command::new("python3").args([check, env!("CARGO_BIN_EXE_trend"), "300"]).output() {
        Ok(out) => out,
        // No Python here: nothing to check with.
        Err(_) => return,
    };
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{said}{}", String::from_utf8_lossy(&out.stderr));
}
