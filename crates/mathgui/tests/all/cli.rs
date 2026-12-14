//! The command line.

use std::ffi::OsString;

use mathgui::cli::{Command, UsageError, parse};

fn run(args: &[&str]) -> Result<Command, UsageError> {
    parse(args.iter().map(OsString::from))
}

#[test]
fn no_arguments_open_a_window() {
    assert_eq!(run(&[]), Ok(Command::Window(None)));
}

#[test]
fn a_file_opens_in_the_window() {
    assert_eq!(
        run(&["sheet.mgw"]),
        Ok(Command::Window(Some("sheet.mgw".into())))
    );
    assert!(run(&["a.mgw", "b.mgw"]).is_err());
}

#[test]
fn help_wins_over_everything_else() {
    assert_eq!(run(&["-h"]), Ok(Command::Help));
    assert_eq!(run(&["--version", "--help"]), Ok(Command::Help));
    assert_eq!(run(&["-V"]), Ok(Command::Version));
}

#[test]
fn rejects_unknown_options_and_arguments() {
    let error = run(&["--frobnicate"]).expect_err("an unknown option");
    assert!(error.0.contains("--frobnicate"), "{error}");
    assert!(error.to_string().contains("Usage:"), "{error}");
}

#[test]
fn eval_takes_one_worksheet_file() {
    assert_eq!(
        run(&["eval", "sheet.mgw"]),
        Ok(Command::Eval("sheet.mgw".into()))
    );
    assert!(run(&["eval"]).is_err());
    assert!(run(&["eval", "a.mgw", "b.mgw"]).is_err());
    assert!(run(&["-V", "eval", "a.mgw"]).is_err());
}

/// `mathgui eval` prints the report of a worksheet, as mathgui-core's golden files have
/// it, and refuses a file that isn't one.
#[test]
fn eval_prints_each_formula_with_its_value() {
    let golden = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../mathgui-core/tests/golden/definitions");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_mathgui"))
        .arg("eval")
        .arg(golden.with_extension("mgw"))
        .output()
        .expect("mathgui runs");
    assert!(output.status.success());
    let expected = std::fs::read_to_string(golden.with_extension("out")).expect("golden");
    assert_eq!(String::from_utf8_lossy(&output.stdout), expected);

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_mathgui"))
        .arg("eval")
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
        .output()
        .expect("mathgui runs");
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("line 1: not a MathGUI worksheet"), "{error}");
}
