//! mathgui: `mathgui [FILE]` opens a window with a worksheet, `mathgui eval FILE` prints a
//! worksheet's formulas with their values.

// A GUI program on Windows, so that it opens no console window (see `cli::attach_console`).
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::process::ExitCode;

use anyhow::{Context, Result, anyhow};
use mathgui::app;
use mathgui::cli::{self, Command, USAGE};
use mathgui_core::evaluator::STACK;

fn main() -> ExitCode {
    let console = cli::attach_console();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            cli::report_error(&format!("{error:#}"), console);
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    match cli::parse(std::env::args_os().skip(1))? {
        Command::Help => println!("mathgui {}\n\n{USAGE}", mathgui_core::version()),
        Command::Version => println!("mathgui {}", mathgui_core::version()),
        Command::Window(path) => app::run(path)?,
        Command::Eval(path) => {
            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("cannot read {}", path.display()))?;
            let worksheet = mathgui_core::worksheet::Worksheet::read(&text)
                .with_context(|| path.display().to_string())?;
            let evaluating = std::thread::Builder::new()
                .stack_size(STACK)
                .spawn(move || worksheet.report())?;
            let report = evaluating.join().map_err(|_| anyhow!("cannot evaluate"))?;
            print!("{report}");
        }
    }
    Ok(())
}
