//! The app's icon: the window's, and the files made from `mathgui.svg` for the packages.

use std::path::PathBuf;

use eframe::egui::IconData;
use eframe::icon_data::from_png_bytes;

fn asset(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// How opaque the pixel at (x, y) is.
fn alpha(icon: &IconData, x: u32, y: u32) -> u8 {
    icon.rgba[((y * icon.width + x) * 4 + 3) as usize]
}

#[test]
fn the_window_has_the_apps_icon() {
    let icon = mathgui::app::icon();
    assert_eq!((icon.width, icon.height), (256, 256));
    assert_eq!(alpha(&icon, 128, 128), 255);
    assert_eq!(alpha(&icon, 1, 1), 0, "a corner");
}

#[test]
fn every_png_has_its_size() {
    for size in [16, 24, 32, 48, 64, 128, 256, 512] {
        let icon = from_png_bytes(&asset(&format!("png/mathgui-{size}.png"))).expect("a PNG");
        assert_eq!((icon.width, icon.height), (size, size));
        assert_eq!(alpha(&icon, size / 2, size / 2), 255, "{size}");
    }
}

#[test]
fn the_dock_icon_has_the_margins_of_macos() {
    let icon = from_png_bytes(&asset("png/mathgui-macos-256.png")).expect("a PNG");
    assert_eq!((icon.width, icon.height), (256, 256));
    // The tile is 206 of 256 pixels (824 of 1024), centered: 25 on each side are free.
    for (x, y) in [(22, 128), (233, 128), (128, 22), (128, 233)] {
        assert_eq!(alpha(&icon, x, y), 0, "margin ({x}, {y})");
    }
    for (x, y) in [(28, 128), (227, 128), (128, 28), (128, 227)] {
        assert_eq!(alpha(&icon, x, y), 255, "tile ({x}, {y})");
    }
}

#[test]
fn the_windows_icon_holds_each_size() {
    let ico = asset("mathgui.ico");
    let number =
        |at: usize| u32::from_le_bytes(ico[at..at + 4].try_into().expect("four bytes")) as usize;
    let count = usize::from(ico[4]);
    let sizes = (0..count).map(|entry| {
        let at = 6 + 16 * entry;
        let (length, offset) = (number(at + 8), number(at + 12));
        let png = from_png_bytes(&ico[offset..offset + length]).expect("a PNG");
        // The entry has 0 for 256.
        assert_eq!(png.width % 256, u32::from(ico[at]));
        png.width
    });
    assert_eq!(sizes.collect::<Vec<_>>(), [16, 24, 32, 48, 64, 256]);
}
