//! Checks for a newer version, answered by a stand-in for GitHub.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use mathgui::action::Action;
use mathgui::app::App;
use mathgui::settings::Settings;
use mathgui::update::{Release, Source, UpdateState};

use crate::ui::{Memory, click_button, press, type_formulas, window};

/// A window that asks `source`, started with what `storage` keeps, checking at startup or not.
fn window_asking(source: &Source, storage: &Memory, at_startup: bool) -> Harness<'static, App> {
    let mut harness = window();
    let settings = Settings {
        check_updates: at_startup,
        ..harness.state().settings().clone()
    };
    harness.state_mut().set_settings(settings);
    let ctx = harness.ctx.clone();
    let source = source.clone();
    harness.state_mut().update_from(&ctx, source, Some(storage));
    harness
}

/// A source whose latest release is `tag`, and how often it was asked.
fn releases(tag: &'static str) -> (Source, Arc<AtomicUsize>) {
    let asked = Arc::new(AtomicUsize::new(0));
    let counter = asked.clone();
    let source = Source::new(move || {
        counter.fetch_add(1, Ordering::SeqCst);
        Ok(Release::from_tag(tag))
    });
    (source, asked)
}

/// Runs frames until the check is over and what it found is shown.
fn finish(harness: &mut Harness<'_, App>) {
    for _ in 0..500 {
        harness.step();
        if !harness.state().checking_for_updates() {
            harness.run_steps(2);
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("the check doesn't end");
}

fn check(harness: &mut Harness<'_, App>) {
    let ctx = harness.ctx.clone();
    harness.state_mut().perform(&ctx, Action::CheckForUpdates);
    finish(harness);
}

fn offered(harness: &Harness<'_, App>) -> bool {
    let shown = harness.query_by_label("MathGUI 999.0.0 is available.");
    assert_eq!(shown.is_some(), harness.state().update_offered().is_some());
    shown.is_some()
}

#[test]
fn a_newer_version_is_offered_at_startup_until_it_is_skipped() {
    let (source, asked) = releases("v999.0.0");
    let mut storage = Memory::default();
    let mut harness = window_asking(&source, &storage, true);
    finish(&mut harness);
    assert!(offered(&harness));
    click_button(&mut harness, "Skip This Version");
    assert!(!offered(&harness));
    eframe::App::save(harness.state_mut(), &mut storage);
    let mut state = UpdateState::load(Some(&storage));
    assert_eq!(state.skipped, Some(semver::Version::new(999, 0, 0)));

    // The same day, no other check runs.
    let harness = window_asking(&source, &storage, true);
    assert!(!harness.state().checking_for_updates());
    assert_eq!(asked.load(Ordering::SeqCst), 1);

    // Later, the version skipped isn't offered at startup, but it is from the menu.
    assert!(state.last_check.take().is_some());
    state.save(&mut storage);
    let mut harness = window_asking(&source, &storage, true);
    finish(&mut harness);
    assert_eq!(asked.load(Ordering::SeqCst), 2);
    assert!(!offered(&harness));
    check(&mut harness);
    assert!(offered(&harness));
    press(&mut harness, eframe::egui::Key::Escape);
    assert!(!offered(&harness));
    assert_eq!(harness.state().notice(), None);
}

#[test]
fn no_check_runs_at_startup_with_the_setting_off() {
    let (source, asked) = releases("v999.0.0");
    let mut harness = window_asking(&source, &Memory::default(), false);
    assert!(!harness.state().checking_for_updates());
    harness.run_steps(4);
    assert_eq!(asked.load(Ordering::SeqCst), 0);
    assert!(!offered(&harness));
}

#[test]
fn an_offer_at_startup_waits_while_a_formula_is_typed() {
    let (source, _) = releases("v999.0.0");
    let mut harness = window();
    type_formulas(&mut harness, &["x := 1"]);
    crate::ui::click_page(&mut harness, eframe::egui::pos2(72.0, 304.0));
    crate::ui::type_text(&mut harness, "y");
    assert!(harness.state().sheet().editing().is_some());
    let ctx = harness.ctx.clone();
    let storage = Memory::default();
    harness
        .state_mut()
        .update_from(&ctx, source, Some(&storage));
    finish(&mut harness);
    assert!(!offered(&harness));
    press(&mut harness, eframe::egui::Key::Escape);
    harness.run_steps(2);
    assert!(offered(&harness));
}

#[test]
fn check_for_updates_reports_every_answer() {
    let notice = |source: Source| {
        let mut storage = Memory::default();
        let mut harness = window_asking(&source, &storage, false);
        check(&mut harness);
        assert!(!offered(&harness));
        eframe::App::save(harness.state_mut(), &mut storage);
        let checked = UpdateState::load(Some(&storage)).last_check.is_some();
        (harness.state().notice().map(str::to_owned), checked)
    };
    let version = mathgui_core::version();
    let latest = Some(format!("MathGUI {version} is the latest version."));
    let running = Source::new(move || Ok(Release::from_tag(version)));
    assert_eq!(notice(running), (latest.clone(), true));
    // Before the first release.
    assert_eq!(notice(Source::new(|| Ok(None))), (latest, true));
    let (told, checked) = notice(Source::new(|| Err(anyhow::anyhow!("cannot reach GitHub"))));
    let error = "Cannot check for updates: cannot reach GitHub";
    assert_eq!(told.as_deref(), Some(error));
    assert!(!checked);
}
