//! Files handed over by the system: the inbox, and on macOS the method added to the app
//! delegate that fills it; how the window opens what is in it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{Key, pos2};
use egui_kittest::Harness;
use mathgui::app::{App, Pending};
use mathgui::opened::Inbox;

use crate::ui::{
    Memory, click_button, click_page, math, press, regions, scratch, type_formulas, type_text,
    window, worksheet_file,
};

/// A window that opens what arrives in the inbox.
fn window_receiving() -> (Harness<'static, App>, Arc<Inbox>) {
    let mut harness = window();
    let inbox = Arc::new(Inbox::new());
    let ctx = harness.ctx.clone();
    harness.state_mut().receive_opened(&ctx, inbox.clone());
    (harness, inbox)
}

fn path<'a>(harness: &'a Harness<'_, App>) -> Option<&'a Path> {
    harness.state().path()
}

#[test]
fn a_file_the_app_was_started_for_takes_the_tours_place() {
    let dir = scratch("opened-start");
    let file = dir.join("a.mgw");
    worksheet_file(&file, "a := 1");
    let (mut harness, inbox) = window_receiving();
    inbox.push([file.clone()]);
    let mut storage = Memory::default();
    harness.state_mut().open_first(None, Some(&storage));
    harness.run_steps(2);
    assert_eq!(path(&harness), Some(file.as_path()));
    assert_eq!(regions(&harness), [math(72.0, 72.0, "a := 1")]);
    // The tour is left for the next start.
    eframe::App::save(harness.state_mut(), &mut storage);
    let mut harness = window();
    harness.state_mut().open_first(None, Some(&storage));
    assert_eq!(regions(&harness), crate::ui::tour().regions);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn unsaved_changes_are_asked_about_before_a_file_opens() {
    let dir = scratch("opened-unsaved");
    let (a, b) = (dir.join("a.mgw"), dir.join("b.mgw"));
    worksheet_file(&a, "a := 1");
    worksheet_file(&b, "b := 2");
    let (mut harness, inbox) = window_receiving();
    type_formulas(&mut harness, &["x := 1"]);
    let typed = regions(&harness);
    inbox.push([a.clone()]);
    harness.run_steps(2);
    assert_eq!(harness.state().question(), Some(&Pending::Open(a.clone())));
    assert_eq!(regions(&harness), typed);
    // Another file waits for the answer.
    inbox.push([b.clone()]);
    harness.run_steps(2);
    assert_eq!(harness.state().question(), Some(&Pending::Open(a)));
    click_button(&mut harness, "Don't Save");
    harness.run_steps(2);
    assert_eq!(path(&harness), Some(b.as_path()));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_file_already_shown_keeps_its_changes() {
    let dir = scratch("opened-again");
    let file = dir.join("a.mgw");
    worksheet_file(&file, "a := 1");
    let (mut harness, inbox) = window_receiving();
    inbox.push([file.clone()]);
    harness.run_steps(2);
    click_page(&mut harness, pos2(200.0, 200.0));
    type_text(&mut harness, "x := 1");
    press(&mut harness, Key::Enter);
    let typed = regions(&harness);
    assert_eq!(typed.len(), 2);
    inbox.push([dir.join(".").join("a.mgw")]);
    harness.run_steps(2);
    assert_eq!(harness.state().question(), None);
    assert_eq!(regions(&harness), typed);
    assert!(harness.state().modified());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn inbox_keeps_paths_until_taken() {
    let inbox = Inbox::new();
    assert!(inbox.is_empty());
    inbox.push([PathBuf::from("a.mgw")]);
    inbox.push([PathBuf::from("b.mgw"), PathBuf::from("c.mgw")]);
    assert!(!inbox.is_empty());
    assert_eq!(inbox.take(), ["a.mgw", "b.mgw", "c.mgw"].map(PathBuf::from));
    assert!(inbox.is_empty());
    assert!(inbox.take().is_empty());
}

/// `application:openURLs:`, added to a class of the test's own (winit's delegate needs an
/// event loop on the main thread), passes on the paths of file URLs only.
#[cfg(target_os = "macos")]
#[test]
#[allow(unsafe_code)]
fn open_urls_puts_file_paths_in_the_inbox() {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject};
    use objc2::{ClassType, define_class, msg_send};
    use objc2_foundation::{NSArray, NSString, NSURL};

    define_class!(
        #[unsafe(super(NSObject))]
        #[name = "MathguiTestDelegate"]
        struct TestDelegate;
    );

    let inbox = Arc::new(Inbox::new());
    mathgui::opened::receive_on(inbox.clone());
    assert!(mathgui::opened::add_open_urls(TestDelegate::class()));
    // Added once; an existing method stays.
    assert!(!mathgui::opened::add_open_urls(TestDelegate::class()));

    let file = NSURL::fileURLWithPath(&NSString::from_str("/tmp/mathgui test/a.mgw"));
    let web =
        NSURL::URLWithString(&NSString::from_str("https://example.com/b.mgw")).expect("a URL");
    let urls = NSArray::from_retained_slice(&[file, web]);
    // SAFETY: a fresh object of a plain NSObject subclass; the method was added above with
    // the signature used here.
    unsafe {
        let delegate: Retained<TestDelegate> = msg_send![TestDelegate::class(), new];
        let _: () = msg_send![
            &*delegate,
            application: std::ptr::null::<AnyObject>(),
            openURLs: &*urls
        ];
    }
    assert_eq!(inbox.take(), [PathBuf::from("/tmp/mathgui test/a.mgw")]);
}
