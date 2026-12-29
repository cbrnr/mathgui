//! Unsaved changes kept while they are made, and restored after the program ended without
//! saving them.

use std::path::{Path, PathBuf};

use eframe::egui::Key;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use mathgui::app::App;
use mathgui_core::worksheet::Worksheet;

use crate::ui::{
    Dialogs, calculate, click_button, command, math, press_command, regions, scratch,
    type_formulas, window,
};

/// A window that keeps its copies in `dir`.
fn window_keeping(dir: &Path) -> Harness<'static, App> {
    let mut harness = window();
    harness.state_mut().recover_from(&dir.join("recovery"));
    harness.run_steps(2);
    harness
}

/// How many copies there are in `dir`, once what `harness` had to write is written: its window
/// ends as if it crashed.
fn copies_after_crash(harness: Harness<'_, App>, dir: &Path) -> usize {
    drop(harness);
    copies(dir)
}

fn copies(dir: &Path) -> usize {
    let Ok(files) = std::fs::read_dir(dir.join("recovery")) else {
        return 0;
    };
    let paths = files.map(|file| file.expect("a file").path());
    let copies = paths.filter(|path| path.extension().is_some_and(|e| e == "recovery"));
    copies.count()
}

/// Long enough for changes to be kept.
fn wait(harness: &mut Harness<'_, App>) {
    harness.run_steps(16);
}

fn asked(harness: &Harness<'_, App>) -> bool {
    harness
        .query_by_label_contains("Restore the unsaved")
        .is_some()
}

#[test]
fn unsaved_changes_are_restored_after_a_crash() {
    let dir = scratch("recovery-crash");
    let mut harness = window_keeping(&dir);
    assert!(!asked(&harness));
    type_formulas(&mut harness, &["x := 1", "x + 1 ="]);
    wait(&mut harness);
    let typed = regions(&harness);
    // Another window doesn't take them while this one is open.
    let other = window_keeping(&dir);
    assert!(!asked(&other));
    drop(other);
    assert_eq!(copies_after_crash(harness, &dir), 1);

    let mut harness = window_keeping(&dir);
    assert!(harness.query_by_label_contains("Untitled?").is_some());
    click_button(&mut harness, "Restore");
    assert!(!asked(&harness));
    assert_eq!(regions(&harness), typed);
    assert_eq!(harness.state().path(), None);
    assert!(harness.state().modified());
    calculate(&mut harness);
    // They stay kept, so a second crash loses nothing either.
    assert_eq!(copies_after_crash(harness, &dir), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_restored_worksheet_keeps_its_file() {
    let dir = scratch("recovery-file");
    let file = dir.join("sheet.mgw");
    let sheet = Worksheet {
        regions: vec![math(72.0, 72.0, "a := 1")],
        ..Worksheet::default()
    };
    std::fs::write(&file, sheet.write()).expect("written");
    let mut harness = window_keeping(&dir);
    harness.state_mut().open(&file);
    type_formulas(&mut harness, &["b := 2"]);
    wait(&mut harness);
    drop(harness);
    // The file itself wasn't touched.
    assert_eq!(std::fs::read_to_string(&file).expect("read"), sheet.write());

    let mut harness = window_keeping(&dir);
    assert!(harness.query_by_label_contains("sheet.mgw?").is_some());
    click_button(&mut harness, "Restore");
    assert_eq!(harness.state().path(), Some(file.as_path()));
    assert!(harness.state().modified());
    press_command(&mut harness, command(), Key::S);
    assert!(!harness.state().modified());
    let saved = std::fs::read_to_string(&file).expect("read");
    assert!(saved.contains("b := 2"), "{saved}");
    harness.run_steps(2);
    assert_eq!(copies_after_crash(harness, &dir), 0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn nothing_is_left_of_changes_saved_undone_or_let_go() {
    let dir = scratch("recovery-gone");
    let save: PathBuf = dir.join("saved.mgw");
    for end in ["save", "undo", "exit", "new"] {
        let mut harness = window_keeping(&dir);
        harness.state_mut().set_dialogs(Box::new(Dialogs {
            save: Some(save.clone()),
            ..Dialogs::default()
        }));
        type_formulas(&mut harness, &["x := 1"]);
        wait(&mut harness);
        match end {
            "save" => press_command(&mut harness, command(), Key::S),
            "undo" => {
                while harness.state().modified() {
                    press_command(&mut harness, command(), Key::Z);
                }
            }
            "exit" => {
                press_command(&mut harness, command(), Key::Q);
                click_button(&mut harness, "Don't Save");
                eframe::App::on_exit(harness.state_mut());
            }
            _ => {
                press_command(&mut harness, command(), Key::N);
                click_button(&mut harness, "Don't Save");
            }
        }
        harness.run_steps(2);
        assert_eq!(copies_after_crash(harness, &dir), 0, "{end}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_end_nobody_was_asked_about_keeps_the_last_changes() {
    let dir = scratch("recovery-shutdown");
    let mut harness = window_keeping(&dir);
    // Not long enough ago to be kept yet.
    type_formulas(&mut harness, &["x := 1"]);
    eframe::App::on_exit(harness.state_mut());
    drop(harness);
    assert!(asked(&window_keeping(&dir)));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn later_asks_again_and_discard_does_not() {
    let dir = scratch("recovery-answers");
    for formula in ["x := 1", "y := 2"] {
        let mut harness = window_keeping(&dir);
        if asked(&harness) {
            click_button(&mut harness, "Later");
        }
        type_formulas(&mut harness, &[formula]);
        wait(&mut harness);
    }
    assert_eq!(copies(&dir), 2);
    // Each is asked about in turn, the latest first; what can't be read is no harm.
    std::fs::write(dir.join("recovery/broken.recovery"), "no worksheet").expect("written");
    let mut harness = window_keeping(&dir);
    if let Some(pictures) = std::env::var_os("MATHGUI_SCREENSHOTS") {
        harness.run_steps(8);
        let picture = harness.render().expect("a picture");
        let path = PathBuf::from(pictures).join("restore.png");
        picture.save(path).expect("written");
    }
    click_button(&mut harness, "Discard");
    assert!(asked(&harness));
    click_button(&mut harness, "Restore");
    assert_eq!(regions(&harness), [math(72.0, 72.0, "x := 1")]);
    let _ = std::fs::remove_dir_all(dir);
}
