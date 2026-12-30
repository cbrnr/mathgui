//! Pages: sheets of paper with gaps between them, page breaks, the page size, and the PDF
//! file they are exported to.

use eframe::egui::{self, Color32, Key, Pos2, Rect, Shape, Theme, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use mathgui::action::Action;
use mathgui::app::App;
use mathgui::pdf::{Piece, write};
use mathgui::settings::FormulaMode;
use mathgui::ui::sheet::Shown;
use mathgui_core::headers::{Edge, Side, Slot};
use mathgui_core::look::{Notation, Powers, Rounding};
use mathgui_core::pages::{Margins, PageSize};
use mathgui_core::worksheet::{Content, Format, Highlight, Picture, Region, Worksheet};
use mathgui_layout::{Fonts, layout_text};

use crate::arrange::right_click;
use crate::arrange::{edge, places, selected, window_with};
use crate::ui::{
    Dialogs, SVG, calculate, click, click_page, command, drag, guide, jpeg, math, png, press,
    press_command, regions, scratch, shapes, type_text, window, window_in,
};

/// How far below a page the next one's lines begin.
const PAGE: f32 = 1120.0;

/// Two formulas on the first page and one on the second.
const TWO_PAGES: [(f32, f32, &str); 3] = [
    (72.0, 72.0, "a := 1"),
    (72.0, 200.0, "b := 2"),
    (72.0, PAGE + 80.0, "a + b ="),
];

pub fn perform(harness: &mut Harness<'_, App>, action: Action) {
    let ctx = harness.ctx.clone();
    harness.state_mut().perform(&ctx, action);
    harness.run_steps(3);
}

fn point(harness: &Harness<'_, App>) -> Option<Pos2> {
    harness.state().sheet().point()
}

fn breaks(harness: &Harness<'_, App>) -> Vec<usize> {
    let breaks = &harness.state().sheet().worksheet().breaks;
    breaks.iter().copied().collect()
}

fn lines(harness: &Harness<'_, App>) -> Vec<f32> {
    places(harness).into_iter().map(|(_, y)| y).collect()
}

#[test]
fn pages_are_apart_and_a_click_between_them_puts_no_insertion_point() {
    let mut harness = window_with(&TWO_PAGES);
    perform(&mut harness, Action::Zoom(50));
    let sheet = harness.state().sheet();
    let end = sheet.on_screen(pos2(400.0, PAGE - 1.0));
    let next = sheet.on_screen(pos2(400.0, PAGE));
    // The paper's last three points, and the gap.
    assert!(next.y - end.y > 10.0, "{end:?} {next:?}");
    click(&mut harness, next - vec2(0.0, 6.0));
    assert_eq!(point(&harness), None);
    // Just above the end of a page is on it still.
    click(&mut harness, end);
    assert_eq!(point(&harness), Some(pos2(400.0, PAGE - 8.0)));
    click_page(&mut harness, pos2(400.0, PAGE + 80.0));
    assert_eq!(point(&harness), Some(pos2(400.0, PAGE + 80.0)));
}

#[test]
fn a_region_dragged_to_the_next_page_goes_where_the_pointer_is() {
    let mut harness = window_with(&TWO_PAGES);
    perform(&mut harness, Action::Zoom(50));
    let from = edge(&harness, 1);
    let sheet = harness.state().sheet();
    let by = sheet.on_screen(pos2(72.0, PAGE + 200.0)) - sheet.on_screen(pos2(72.0, 200.0));
    drag(&mut harness, from, from + by);
    assert_eq!(lines(&harness), [72.0, PAGE + 200.0, PAGE + 80.0]);
}

#[test]
fn a_page_break_begins_a_new_page_at_the_insertion_point() {
    let mut harness = window_with(&TWO_PAGES);
    click_page(&mut harness, pos2(72.0, 176.0));
    perform(&mut harness, Action::InsertPageBreak);
    let after = [72.0, PAGE + 96.0, 2.0 * PAGE + 80.0];
    assert_eq!(lines(&harness), after);
    assert_eq!(breaks(&harness), [1]);
    assert_eq!(point(&harness), Some(pos2(72.0, PAGE + 72.0)));
    press_command(&mut harness, command(), Key::Z);
    assert_eq!(lines(&harness), [72.0, 200.0, PAGE + 80.0]);
    assert!(breaks(&harness).is_empty());
    assert_eq!(point(&harness), Some(pos2(72.0, 176.0)));
}

#[test]
fn a_page_break_at_a_region_selected_moves_it_to_the_new_page() {
    let mut harness = window_with(&TWO_PAGES);
    let at = edge(&harness, 1);
    click(&mut harness, at);
    perform(&mut harness, Action::InsertPageBreak);
    assert_eq!(lines(&harness), [72.0, PAGE + 72.0, 2.0 * PAGE + 80.0]);
    assert_eq!(selected(&harness), [1]);
}

#[test]
fn a_page_break_below_everything_on_its_page_moves_nothing() {
    let mut harness = window_with(&TWO_PAGES);
    click_page(&mut harness, pos2(72.0, 304.0));
    perform(&mut harness, Action::InsertPageBreak);
    assert_eq!(lines(&harness), TWO_PAGES.map(|(_, y, _)| y));
    // Above what the page begins with already.
    assert_eq!(point(&harness), Some(pos2(72.0, PAGE + 56.0)));
}

#[test]
fn space_before_a_page_break_moves_nothing_after_it() {
    let dir = scratch("break");
    let path = dir.join("sheet.mgw");
    let text = "# mathgui 1\n@break 2\n@math 72,72\na := 1\n@math 72,200\nb := 2\n@math 72,1200\na + b =\n";
    std::fs::write(&path, text).expect("written");
    let mut harness = window();
    harness.state_mut().open(&path);
    let _ = std::fs::remove_dir_all(dir);
    calculate(&mut harness);
    click_page(&mut harness, pos2(72.0, 176.0));
    press(&mut harness, Key::Enter);
    assert_eq!(lines(&harness), [72.0, 224.0, 1200.0]);
    press(&mut harness, Key::Backspace);
    assert_eq!(lines(&harness), [72.0, 200.0, 1200.0]);
}

#[test]
fn backspace_at_the_top_of_the_page_removes_the_page_break() {
    let mut harness = window_with(&TWO_PAGES);
    click_page(&mut harness, pos2(72.0, 176.0));
    perform(&mut harness, Action::InsertPageBreak);
    // Down a line and back first.
    press(&mut harness, Key::Enter);
    press(&mut harness, Key::Backspace);
    assert_eq!(breaks(&harness), [1]);
    press(&mut harness, Key::Backspace);
    assert!(breaks(&harness).is_empty());
    // Together on the first page again, the last page as it was.
    let [first, second, last] = lines(&harness)[..] else {
        panic!("three regions");
    };
    assert_eq!((first, last), (72.0, PAGE + 80.0));
    assert!((96.0..200.0).contains(&second), "{second}");
}

#[test]
fn what_fits_on_the_page_before_goes_there_as_the_page_break_goes() {
    let dir = scratch("fits");
    let path = dir.join("sheet.mgw");
    // Room for one more line above the first page's bottom margin.
    let text = "# mathgui 1\n@break 2\n@math 72,1008\na := 1\n@math 72,1192\nb := 2\n\
        @math 72,1300\nc := 3\n@math 72,2300\na =\n";
    std::fs::write(&path, text).expect("written");
    let mut harness = window();
    harness.state_mut().open(&path);
    let _ = std::fs::remove_dir_all(dir);
    calculate(&mut harness);
    perform(&mut harness, Action::Zoom(50));
    let at = edge(&harness, 1);
    click(&mut harness, at);
    perform(&mut harness, Action::RemovePageBreak);
    assert!(breaks(&harness).is_empty());
    let after = lines(&harness);
    assert!((1024.0..1064.0).contains(&after[1]), "{after:?}");
    // The rest from the page's top on, the next page as it was.
    assert_eq!(after[2..], [PAGE + 72.0, 2300.0]);
    press_command(&mut harness, command(), Key::Z);
    assert_eq!(lines(&harness), [1008.0, 1192.0, 1300.0, 2300.0]);
    assert_eq!(breaks(&harness), [1]);
}

#[test]
fn a_page_is_added_once_the_last_one_is_full() {
    let pages = |content: Content, y: f32| {
        let sheet = Worksheet {
            regions: vec![Region {
                rounding: None,
                powers: None,
                highlight: None,
                x: 72.0,
                y,
                content,
            }],
            ..Worksheet::default()
        };
        let dir = scratch("full-page");
        let path = dir.join("sheet.mgw");
        std::fs::write(&path, sheet.write()).expect("written");
        let mut harness = window();
        harness.state_mut().open(&path);
        harness.run_steps(3);
        let _ = std::fs::remove_dir_all(dir);
        harness.state().sheet().pages()
    };
    let line = || Content::Text("x".into());
    assert_eq!(pages(line(), PAGE - 160.0), 1);
    assert_eq!(pages(line(), PAGE - 72.0), 2);
    // One that begins further up, but reaches down to the end.
    let picture = |height| {
        Content::Picture(Picture {
            width: 100.0,
            height,
            format: Format::Png,
            data: png(20, 20).into(),
        })
    };
    assert_eq!(pages(picture(400.0), 200.0), 1);
    assert_eq!(pages(picture(850.0), 200.0), 2);
}

#[test]
fn the_guide_shows_no_page_after_its_last() {
    let mut harness = window();
    perform(&mut harness, Action::Guide);
    perform(&mut harness, Action::Zoom(50));
    calculate(&mut harness);
    let sheet = harness.state().sheet();
    assert_eq!(sheet.pages(), sheet.worksheet().last_page() + 1);
}

#[test]
fn return_goes_on_on_the_next_page_when_one_is_full() {
    let mut harness = window_with(&[(72.0, 1040.0, "a := 1")]);
    harness.key_press_modifiers(command(), Key::A);
    harness.run_steps(2);
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().sheet().editing(), Some(0));
    press(&mut harness, Key::Enter);
    assert_eq!(point(&harness), Some(pos2(72.0, PAGE + 72.0)));
    type_text(&mut harness, "b := 2");
    assert_eq!(lines(&harness), [1040.0, PAGE + 72.0]);
}

#[test]
fn the_format_is_the_worksheets_and_settings_have_that_of_new_ones() {
    let mut harness = window();
    let choose = |harness: &mut Harness<'_, App>, window: Action, label: &str| {
        perform(harness, window);
        let control = harness.get_by_label(label).rect().center();
        click(harness, control);
        perform(harness, Action::Deselect);
    };
    let size = |harness: &Harness<'_, App>| harness.state().sheet().page_size();
    assert_eq!(size(&harness), PageSize::A4);
    // A new worksheet still empty follows the settings, and isn't changed by it.
    choose(&mut harness, Action::Settings, "Letter");
    assert_eq!(size(&harness), PageSize::Letter);
    assert!(!harness.state().modified());
    // One with something on it doesn't.
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "x := 12500 N =");
    press(&mut harness, Key::Escape);
    choose(&mut harness, Action::Settings, "A4");
    assert_eq!(size(&harness), PageSize::Letter);
    // Its own format is set apart from the settings, and undo takes it back.
    choose(&mut harness, Action::WorksheetFormat, "A4");
    choose(&mut harness, Action::WorksheetFormat, "Muted");
    let sheet = harness.state().sheet().worksheet();
    assert_eq!(sheet.page_size, PageSize::A4);
    assert!(!sheet.look.muted_units);
    assert!(harness.state().settings().format.look.muted_units);
    press_command(&mut harness, command(), Key::Z);
    assert!(harness.state().sheet().worksheet().look.muted_units);
    press_command(&mut harness, command(), Key::Z);
    assert_eq!(size(&harness), PageSize::Letter);
}

#[test]
fn results_are_shown_as_the_worksheet_format_says() {
    let mut harness = window();
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "x := 12500.123 N =");
    press(&mut harness, Key::Escape);
    let shown = |harness: &mut Harness<'_, App>| {
        calculate(harness);
        harness.state().sheet().shown(0)
    };
    let value = |text: &str| Shown::Value(text.into());
    // New worksheets have prefixes.
    assert_eq!(shown(&mut harness), value("12.5001 kN"));
    perform(&mut harness, Action::WorksheetFormat);
    let press_label = |harness: &mut Harness<'_, App>, label: &str| {
        let control = harness.get_by_label(label).rect().center();
        click(harness, control);
    };
    press_label(&mut harness, "SI Prefixes");
    assert_eq!(shown(&mut harness), value("12500.1 N"));
    press_label(&mut harness, "Scientific");
    assert_eq!(shown(&mut harness), value("1.25001e4 N"));
    press_label(&mut harness, "Engineering");
    assert_eq!(shown(&mut harness), value("12.5001e3 N"));
    press_label(&mut harness, "Decimal Places");
    assert_eq!(shown(&mut harness), value("12.50e3 N"));
    // How many of them, from the menu.
    let menu = harness
        .get_by_role(egui::accesskit::Role::ComboBox)
        .rect()
        .center();
    click(&mut harness, menu);
    press_label(&mut harness, "4 Places");
    assert_eq!(shown(&mut harness), value("12.5001e3 N"));
    // Esc closes the window, not the worksheet's selection.
    press(&mut harness, Key::Escape);
    assert!(!harness.state().format_open());
}

#[test]
fn new_regions_and_headers_begin_at_the_margins() {
    let mut harness = window();
    let choose = |harness: &mut Harness<'_, App>, margins: Margins| {
        perform(harness, Action::WorksheetFormat);
        let radio = harness.get_by_label(margins.label()).rect().center();
        click(harness, radio);
        perform(harness, Action::Deselect);
    };
    choose(&mut harness, Margins::Wide);
    assert_eq!(harness.state().sheet().margins(), Margins::Wide);
    perform(&mut harness, Action::InsertPlot);
    type_text(&mut harness, "x for x in 0..1");
    press(&mut harness, Key::Escape);
    assert_eq!(regions(&harness)[0].x, 96.0);
    // What is on the page stays where it is, and undo takes the margins back.
    choose(&mut harness, Margins::Narrow);
    assert_eq!(harness.state().sheet().margins(), Margins::Narrow);
    assert_eq!(regions(&harness)[0].x, 96.0);
    press_command(&mut harness, command(), Key::Z);
    assert_eq!(harness.state().sheet().margins(), Margins::Wide);
}

#[test]
fn marks_at_the_corners_show_the_margins_while_a_region_is_edited() {
    // The marks' lines, from the page's left top corner.
    let marks = |harness: &Harness<'_, App>| {
        let page = harness.state().sheet().on_screen(pos2(0.0, 0.0));
        let lines = shapes(harness).into_iter().filter_map(|shape| match shape {
            Shape::LineSegment { points, .. }
                if (points[0].distance(points[1]) - 12.0).abs() < 0.1 =>
            {
                Some(points.map(|at| at - page.to_vec2()))
            }
            _ => None,
        });
        // Not those of the toolbar's icons, above the page.
        lines
            .filter(|line| line[0].y > 0.0)
            .collect::<Vec<[Pos2; 2]>>()
    };
    let mut harness = window();
    click_page(&mut harness, pos2(72.0, 96.0));
    assert!(marks(&harness).is_empty());
    type_text(&mut harness, "x := 1");
    // Each side is on the grid.
    let between = Rect::from_min_max(pos2(72.0, 56.0), pos2(720.0, 1064.0));
    let drawn = marks(&harness);
    assert_eq!(drawn.len(), 8);
    for corner in [
        between.left_top(),
        between.right_top(),
        between.left_bottom(),
        between.right_bottom(),
    ] {
        assert_eq!(drawn.iter().filter(|line| line[0] == corner).count(), 2);
    }
    // They point into the margins, away from what is between them.
    assert!(drawn.iter().all(|line| !between.contains(line[1])));
    press(&mut harness, Key::Escape);
    harness.run_steps(2);
    assert!(marks(&harness).is_empty());
}

/// Every worksheet that comes with MathGUI, its results too, stays between its margins.
#[test]
fn the_examples_are_between_their_margins() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    let mut count = 0;
    for entry in std::fs::read_dir(dir).expect("the examples") {
        let path = entry.expect("a file").path();
        if path.extension().is_none_or(|e| e != "mgw") {
            continue;
        }
        count += 1;
        let mut harness = window();
        harness.state_mut().open(&path);
        calculate(&mut harness);
        let sizes = harness.state().sheet().measure();
        let sheet = harness.state().sheet().worksheet();
        let (start, end) = sheet.between_margins();
        let beyond: Vec<_> = sheet
            .regions
            .iter()
            .zip(sizes)
            .map(|(region, size)| {
                let at = pos2(region.x, region.y - size.baseline);
                let rect = Rect::from_min_size(at, vec2(size.width, size.height));
                let (first, last) = sheet.lines_between_margins(sheet.page_of(region.y));
                let room = Rect::from_min_max(pos2(start, first), pos2(end, last));
                (rect, room)
            })
            .filter(|(rect, room)| !room.contains_rect(*rect))
            .collect();
        assert!(beyond.is_empty(), "{path:?}: {beyond:?}");
    }
    assert!(count > 0);
}

/// How often `what` is in `data`.
fn count(data: &[u8], what: &str) -> usize {
    data.windows(what.len())
        .filter(|w| *w == what.as_bytes())
        .count()
}

/// The PDF file `worksheet` is exported to, named `sheet.mgw`.
fn export(name: &str, worksheet: &Worksheet) -> Vec<u8> {
    let (data, notice) = export_telling(name, worksheet);
    assert_eq!(notice, None);
    data
}

/// The PDF file `worksheet` is exported to, and what the window tells then.
fn export_telling(name: &str, worksheet: &Worksheet) -> (Vec<u8>, Option<String>) {
    let dir = scratch(name);
    let path = dir.join("sheet.mgw");
    std::fs::write(&path, worksheet.write()).expect("written");
    let mut harness = window();
    harness.state_mut().open(&path);
    harness.state_mut().set_dialogs(Box::new(Dialogs {
        export: Some(dir.clone()),
        ..Dialogs::default()
    }));
    // The results may not be there yet; the file waits for them.
    perform(&mut harness, Action::ExportPdf);
    calculate(&mut harness);
    let notice = harness.state().notice().map(str::to_owned);
    assert!(!harness.state().modified());
    let data = std::fs::read(dir.join("sheet.pdf")).expect("exported");
    let _ = std::fs::remove_dir_all(dir);
    (data, notice)
}

#[test]
fn the_guide_exports_as_a_page_of_pdf_for_each_of_its_own() {
    let mut sheet = guide();
    let data = export("pdf", &sheet);
    assert!(data.starts_with(b"%PDF-"));
    assert_eq!(count(&data, "/MediaBox[0 0 595.276 841.89]"), 10);
    assert_eq!(count(&data, "https://en.wikipedia.org"), 1);
    // The PDF's fonts are subsets: the math font alone is larger.
    assert!(data.len() < 600_000, "{}", data.len());
    sheet.set_page_size(PageSize::Letter);
    let data = export("pdf-letter", &sheet);
    // Each page breaks where it did.
    assert_eq!(count(&data, "/MediaBox[0 0 612 792]"), 10);
}

#[test]
fn pictures_are_exported() {
    let picture = |y: f32, format, data: Vec<u8>| Region {
        rounding: None,
        powers: None,
        highlight: None,
        x: 72.0,
        y,
        content: Content::Picture(Picture {
            width: 160.0,
            height: 80.0,
            format,
            data: data.into(),
        }),
    };
    let mut sheet = Worksheet {
        regions: vec![
            picture(200.0, Format::Png, png(200, 100)),
            picture(300.0, Format::Jpeg, jpeg(200, 100, 96)),
            picture(400.0, Format::Svg, SVG.as_bytes().to_vec()),
        ],
        ..Worksheet::default()
    };
    let data = export("pictures", &sheet);
    assert_eq!(count(&data, "/Subtype/Image"), 2);
    if let Some(dir) = std::env::var_os("MATHGUI_SCREENSHOTS") {
        let path = std::path::Path::new(&dir).join("pictures.pdf");
        std::fs::write(path, &data).expect("written");
    }
    // One that can't be read is told about, not left out.
    sheet
        .regions
        .push(picture(500.0, Format::Png, vec![1, 2, 3]));
    let mut harness = window();
    let dir = scratch("unreadable");
    let path = dir.join("sheet.mgw");
    std::fs::write(&path, sheet.write()).expect("written");
    harness.state_mut().open(&path);
    let error = harness.state().sheet().pdf("x").expect_err("no file");
    assert!(error.contains("picture"), "{error}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn characters_the_texts_font_lacks_are_exported_in_others() {
    let fonts = Fonts::embedded();
    let export = |text: &str| {
        let blocks = mathgui_core::markdown::parse(text);
        let laid = layout_text(&fonts, &blocks, 15.0, Notation::default());
        let colors = vec![Color32::BLACK; laid.items.len()];
        let page = vec![Piece::Items(pos2(72.0, 72.0), &laid.items, colors)];
        write("x", PageSize::A4, &[page]).expect("a file")
    };
    let fonts_in = |data: &[u8]| count(data, "/Subtype/Type0");
    assert_eq!(fonts_in(&export("Größe")), 1);
    // The arrow is in the math font.
    assert_eq!(fonts_in(&export("Größe ⟹")), 2);
    // Whether the system has a font for them or not.
    let foreign = export("Größe ⟹ ☁ 日本 \u{10FFFD}");
    assert!(fonts_in(&foreign) >= 2);
    if let Some(dir) = std::env::var_os("MATHGUI_SCREENSHOTS") {
        let path = std::path::Path::new(&dir).join("fonts.pdf");
        std::fs::write(path, &foreign).expect("written");
    }
}

#[test]
fn headers_and_footers_are_exported_on_every_page() {
    let mut sheet = guide();
    sheet.headers.clear();
    let without = export("no-headers", &sheet);
    let slot = |edge, side| Slot { edge, side };
    let link = "[p. {page} of {pages}](https://example.org/p)";
    sheet.set_header(slot(Edge::Header, Side::Left), link);
    sheet.set_header(slot(Edge::Footer, Side::Right), "{title}, {date}");
    let with = export("headers", &sheet);
    assert_eq!(count(&without, "https://example.org/p"), 0);
    assert_eq!(count(&with, "https://example.org/p"), 10);
    assert_eq!(count(&with, "/MediaBox"), 10);
}

#[test]
fn a_region_past_its_pages_end_goes_on_on_the_next_page() {
    let mut harness = window_with(&[(72.0, 1112.0, "a := 1/2")]);
    calculate(&mut harness);
    let data = harness.state().sheet().pdf("x").expect("a file");
    assert_eq!(count(&data, "/MediaBox"), 2);
    let empty = window().state().sheet().pdf("x").expect("a file");
    assert_eq!(count(&empty, "/MediaBox"), 1);
    assert_eq!(regions(&harness).len(), 1);
}

#[test]
fn screenshots() {
    let Some(dir) = std::env::var_os("MATHGUI_SCREENSHOTS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::write(dir.join("guide.pdf"), export("screenshot", &guide())).expect("written");
    let tour = crate::ui::tour();
    std::fs::write(dir.join("tour.pdf"), export("tour", &tour)).expect("written");
    for (name, theme) in [("light", Theme::Light), ("dark", Theme::Dark)] {
        let mut harness = window();
        perform(&mut harness, Action::Guide);
        perform(&mut harness, Action::Zoom(50));
        click_page(&mut harness, pos2(72.0, 1072.0));
        harness.ctx.set_theme(theme);
        calculate(&mut harness);
        harness.run_steps(3);
        let image = harness.render().expect("a screenshot");
        image
            .save(dir.join(format!("pages-{name}.png")))
            .expect("the screenshot is written");
    }
}

#[test]
fn regions_that_reach_off_the_page_are_marked_and_told_of() {
    const MARK: &str = "Reaches off the page: the PDF cuts it off here";
    let marks = |regions: &[(f32, f32, &str)]| {
        let mut harness = window_with(regions);
        calculate(&mut harness);
        harness.run_steps(2);
        harness.query_all_by_label(MARK).count()
    };
    // As close to the edge as a region goes, but on the page.
    assert_eq!(marks(&[(72.0, 72.0, "a := 1"), (784.0, 120.0, "1")]), 0);
    // The formula has room, its result has not.
    assert_eq!(marks(&[(740.0, 72.0, "2/3")]), 0);
    let off = [(740.0, 72.0, "2/3 ="), (72.0, 120.0, "a := 1")];
    assert_eq!(marks(&off), 1);
    let sheet = Worksheet {
        regions: off.map(|(x, y, text)| math(x, y, text)).into(),
        ..Worksheet::default()
    };
    let (data, notice) = export_telling("off-page", &sheet);
    assert!(data.starts_with(b"%PDF-"));
    assert!(notice.is_some_and(|n| n.starts_with("1 region reaches off the page")));
}

#[test]
fn single_results_are_rounded_on_their_own() {
    let formula = "10/3 =";
    let mut harness = window_with(&[(72.0, 72.0, formula), (72.0, 120.0, formula)]);
    calculate(&mut harness);
    let shown = |harness: &Harness<'_, App>| {
        [0, 1].map(|index| match harness.state().sheet().shown(index) {
            Shown::Value(value) => value,
            other => format!("{other:?}"),
        })
    };
    // Without a formula chosen, nothing happens.
    perform(&mut harness, Action::MoreDecimals);
    assert_eq!(shown(&harness), ["3.33333", "3.33333"]);
    // The toolbar's buttons begin with what the result shows.
    let at = edge(&harness, 0);
    click(&mut harness, at);
    let press_button = |harness: &mut Harness<'_, App>, label: &str| {
        let button = harness.get_by_label(label).rect().center();
        click(harness, button);
    };
    for result in ["3.3333", "3.333", "3.33"] {
        press_button(&mut harness, "Fewer Decimals");
        assert_eq!(shown(&harness), [result, "3.33333"]);
    }
    assert_eq!(regions(&harness)[0].rounding, Some(Rounding::Decimals(2)));
    // A copy has it too.
    perform(&mut harness, Action::Duplicate);
    assert_eq!(regions(&harness)[2].rounding, Some(Rounding::Decimals(2)));
    // All those selected get the same number, one more than any had.
    perform(&mut harness, Action::SelectAll);
    press_button(&mut harness, "More Decimals");
    assert_eq!(shown(&harness), ["3.333333", "3.333333"]);
    perform(&mut harness, Action::ResetDecimals);
    assert_eq!(shown(&harness), ["3.33333", "3.33333"]);
    press_command(&mut harness, command(), Key::Z);
    assert_eq!(shown(&harness), ["3.333333", "3.333333"]);
    // There are never fewer than none.
    for _ in 0..8 {
        perform(&mut harness, Action::FewerDecimals);
    }
    assert_eq!(shown(&harness), ["3", "3"]);
}

#[test]
fn single_results_have_powers_of_ten_on_their_own() {
    let formulas = [
        (72.0, 72.0, "3910 ="),
        (72.0, 120.0, "0.0235 ="),
        (72.0, 168.0, "a := 1"),
    ];
    let mut harness = window_with(&formulas);
    calculate(&mut harness);
    let shown = |harness: &Harness<'_, App>| {
        [0, 1].map(|index| match harness.state().sheet().shown(index) {
            Shown::Value(value) => value,
            other => format!("{other:?}"),
        })
    };
    let scientific = Action::PowersOfTen(Some(Powers::Scientific));
    // Without a formula chosen, nothing happens.
    perform(&mut harness, scientific);
    assert_eq!(shown(&harness), ["3910", "0.0235"]);
    let at = edge(&harness, 0);
    click(&mut harness, at);
    assert_eq!(harness.state().sheet().powers_chosen(), [None]);
    // From the Edit menu's submenu.
    let edit = harness.get_by_label("Edit").rect().center();
    click(&mut harness, edit);
    for label in ["Powers of Ten", "Scientific"] {
        let item = harness.get_by_label_contains(label).rect().center();
        click(&mut harness, item);
        harness.run_steps(4);
    }
    assert_eq!(shown(&harness), ["3.91e3", "0.0235"]);
    assert_eq!(
        harness.state().sheet().powers_chosen(),
        [Some(Powers::Scientific)]
    );
    // Beside its decimals, which are reset on their own.
    perform(&mut harness, Action::FewerDecimals);
    assert_eq!(shown(&harness), ["3.9e3", "0.0235"]);
    perform(&mut harness, Action::ResetDecimals);
    assert_eq!(shown(&harness), ["3.91e3", "0.0235"]);
    // All those selected that show a result.
    perform(&mut harness, Action::SelectAll);
    perform(&mut harness, scientific);
    assert_eq!(shown(&harness), ["3.91e3", "2.35e-2"]);
    assert_eq!(regions(&harness)[2].powers, None);
    perform(&mut harness, Action::PowersOfTen(None));
    assert_eq!(shown(&harness), ["3910", "0.0235"]);
    press_command(&mut harness, command(), Key::Z);
    assert_eq!(shown(&harness), ["3.91e3", "2.35e-2"]);
}

/// The backgrounds of highlights in light mode, in the order of `Highlight::ALL`.
const HIGHLIGHTS: [Color32; 4] = [
    Color32::from_rgb(255, 241, 160),
    Color32::from_rgb(255, 220, 224),
    Color32::from_rgb(210, 231, 255),
    Color32::from_rgb(208, 242, 194),
];

/// The rectangles filled with a highlight's color, and the colors.
fn highlights(harness: &Harness<'_, App>) -> Vec<(Rect, Highlight)> {
    let rects = shapes(harness).into_iter().filter_map(|shape| match shape {
        egui::Shape::Rect(rect) => {
            let color = HIGHLIGHTS.iter().position(|&color| color == rect.fill)?;
            Some((rect.rect, Highlight::ALL[color]))
        }
        _ => None,
    });
    rects.collect()
}

#[test]
fn formulas_are_highlighted_on_the_page_and_in_files() {
    let mut harness = window_with(&[(72.0, 72.0, "10/3 ="), (72.0, 160.0, "a := 1")]);
    harness.ctx.set_theme(Theme::Light);
    calculate(&mut harness);
    // Without a formula chosen, nothing happens.
    perform(&mut harness, Action::Highlight(Some(Highlight::Yellow)));
    assert!(highlights(&harness).is_empty());
    let at = edge(&harness, 0);
    click(&mut harness, at);
    let edit = harness.get_by_label("Edit").rect().center();
    click(&mut harness, edit);
    let submenu = harness.get_by_label_contains("Highlight").rect().center();
    click(&mut harness, submenu);
    harness.run_steps(2);
    let item = harness.get_by_label("Yellow").rect().center();
    click(&mut harness, item);
    harness.run_steps(4);
    // Around the formula and its result.
    let region = harness.state().sheet().region_rect(0).expect("drawn");
    assert_eq!(
        highlights(&harness),
        [(region.expand(4.0), Highlight::Yellow)]
    );
    // In the files too, with the background's edge inside.
    let (_, svg) = export_svg(&mut harness, "svg-highlight");
    assert_eq!(count(svg.as_bytes(), "#fff1a0"), 1);
    let width = read_svg(&svg).size().width();
    assert!((width - region.width() - 12.0).abs() < 1.0, "{width}");
    let mut sheet = harness.state().sheet().worksheet().clone();
    let with = export("highlight", &sheet).len();
    sheet.regions[0].highlight = None;
    assert!(with > export("no-highlight", &sheet).len());
    // All those selected get one, then none.
    perform(&mut harness, Action::SelectAll);
    assert_eq!(
        harness.state().sheet().highlights_chosen(),
        [None, Some(Highlight::Yellow)]
    );
    perform(&mut harness, Action::Highlight(Some(Highlight::Yellow)));
    harness.run_steps(2);
    assert_eq!(highlights(&harness).len(), 2);
    perform(&mut harness, Action::Duplicate);
    assert!(
        regions(&harness)
            .iter()
            .all(|region| region.highlight.is_some())
    );
    assert_eq!(regions(&harness).len(), 4);
    perform(&mut harness, Action::SelectAll);
    perform(&mut harness, Action::Highlight(None));
    harness.run_steps(2);
    assert!(highlights(&harness).is_empty());
    press_command(&mut harness, command(), Key::Z);
    harness.run_steps(2);
    assert_eq!(highlights(&harness).len(), 4);
}

#[test]
fn a_formula_stays_highlighted_while_it_is_edited() {
    for mode in [FormulaMode::Graphical, FormulaMode::Text] {
        let mut harness = window_in(mode);
        harness.ctx.set_theme(Theme::Light);
        click_page(&mut harness, pos2(72.0, 72.0));
        type_text(&mut harness, "1+2");
        perform(&mut harness, Action::Highlight(Some(Highlight::Yellow)));
        harness.run_steps(2);
        let before = highlights(&harness);
        assert_eq!(before.len(), 1, "{mode:?}");
        // The formula has the keyboard still, and its background grows with it.
        type_text(&mut harness, "+100000");
        harness.run_steps(2);
        let Content::Math(formula) = &regions(&harness)[0].content else {
            panic!("no formula");
        };
        assert_eq!(formula.replace(' ', ""), "1+2+100000");
        assert!(highlights(&harness)[0].0.width() > before[0].0.width());
    }
}

/// A right click's menu shows the colors as swatches.
#[test]
fn a_right_click_highlights_in_a_color() {
    let mut harness = window_with(&[(72.0, 72.0, "10/3 ="), (72.0, 160.0, "a := 1")]);
    harness.ctx.set_theme(Theme::Light);
    calculate(&mut harness);
    for color in Highlight::ALL {
        let at = edge(&harness, 0);
        right_click(&mut harness, at);
        let swatch = harness.get_by_label(color.label()).rect().center();
        click(&mut harness, swatch);
        harness.run_steps(4);
        assert_eq!(regions(&harness)[0].highlight, Some(color));
        assert_eq!(regions(&harness)[1].highlight, None);
        let shown: Vec<Highlight> = highlights(&harness).into_iter().map(|h| h.1).collect();
        assert_eq!(shown, [color]);
    }
    let at = edge(&harness, 0);
    right_click(&mut harness, at);
    let none = harness.get_by_label("None").rect().center();
    click(&mut harness, none);
    harness.run_steps(4);
    assert!(highlights(&harness).is_empty());
}

/// Pictures of the Worksheet Format and Settings windows, light and dark, into the directory
/// `MATHGUI_SCREENSHOTS`; skipped without it.
#[test]
fn screenshots_of_the_format() {
    let Some(dir) = std::env::var_os("MATHGUI_SCREENSHOTS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    for (name, theme) in [("light", Theme::Light), ("dark", Theme::Dark)] {
        let mut harness = window_with(&[(72.0, 72.0, "10/3 =")]);
        harness.ctx.set_theme(theme);
        perform(&mut harness, Action::SelectAll);
        let edit = harness.get_by_label("Edit").rect().center();
        click(&mut harness, edit);
        harness.run_steps(4);
        let picture = harness.render().expect("a picture");
        picture
            .save(dir.join(format!("round-{name}.png")))
            .expect("written");
        let powers = harness.get_by_label_contains("Powers of Ten");
        let powers = powers.rect().center();
        click(&mut harness, powers);
        harness.run_steps(4);
        let picture = harness.render().expect("a picture");
        picture
            .save(dir.join(format!("powers-{name}.png")))
            .expect("written");
        for (window, action) in [
            ("format", Action::WorksheetFormat),
            ("settings", Action::Settings),
        ] {
            let mut harness = window_with(&[(72.0, 72.0, "x := 12500 N =")]);
            harness.ctx.set_theme(theme);
            perform(&mut harness, action);
            harness.run_steps(12);
            let picture = harness.render().expect("a picture");
            picture
                .save(dir.join(format!("{window}-{name}.png")))
                .expect("written");
        }
    }
}

#[test]
fn a_hint_is_nearer_to_its_setting_than_to_the_next() {
    let mut harness = window();
    perform(&mut harness, Action::Settings);
    harness.run_steps(6);
    for (setting, hint, next) in [
        ("System", "System uses", "Graphical"),
        ("Automatic", "3910", "Point"),
        ("Point", "you always type a point", "SI Prefixes"),
        ("SI Prefixes", "With prefixes", "Imaginary Unit"),
    ] {
        let hint = harness.get_by_label_contains(hint).rect();
        let above = hint.top() - harness.get_by_label(setting).rect().bottom();
        let below = harness.get_by_label(next).rect().top() - hint.bottom();
        assert!(
            above >= 0.0 && below > 2.0 * above,
            "{setting}: {above}, {below}"
        );
    }
}

/// The characters drawn in region `index`, from the left.
fn drawn_in(harness: &Harness<'_, App>, index: usize) -> String {
    let region = harness.state().sheet().region_rect(index).expect("drawn");
    let texts = shapes(harness).into_iter().filter_map(|shape| match shape {
        Shape::Text(text) if region.contains(text.visual_bounding_rect().center()) => {
            Some((text.pos.x, text.galley.text()))
        }
        _ => None,
    });
    let mut texts: Vec<_> = texts.collect();
    texts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let drawn: String = texts.into_iter().map(|(_, text)| text).collect();
    drawn.replace(' ', "")
}

#[test]
fn a_decimal_comma_is_shown_but_a_point_is_typed() {
    for mode in [FormulaMode::Graphical, FormulaMode::Text] {
        let mut harness = window_in(mode);
        click_page(&mut harness, pos2(72.0, 72.0));
        type_text(&mut harness, "max(1.5, 0.25) =");
        press(&mut harness, Key::Escape);
        calculate(&mut harness);
        assert_eq!(drawn_in(&harness, 0), "max(1.5,0.25)=1.5");
        perform(&mut harness, Action::WorksheetFormat);
        let comma = harness.get_by_label("Comma").rect().center();
        click(&mut harness, comma);
        // The examples in the window have it too.
        harness.get_by_label_contains("12,5 kN");
        perform(&mut harness, Action::Deselect);
        calculate(&mut harness);
        assert_eq!(drawn_in(&harness, 0), "max(1,5;0,25)=1,5");
        // The formula's text and the file have a point.
        let file = harness.state().sheet().worksheet().write();
        assert!(file.contains("@decimal comma") && file.contains("max(1.5, 0.25)"));
        // So does the formula while it is edited.
        let region = harness.state().sheet().region_rect(0).expect("drawn");
        click(&mut harness, region.center());
        harness.run_steps(3);
        assert_eq!(drawn_in(&harness, 0), "max(1.5,0.25)=");
        press(&mut harness, Key::Escape);
        harness.run_steps(3);
        assert_eq!(drawn_in(&harness, 0), "max(1,5;0,25)=1,5");
    }
}

#[test]
fn a_decimal_comma_is_at_a_plots_axes_and_in_a_texts_math() {
    let mut harness = window();
    harness.ctx.set_theme(egui::Theme::Light);
    perform(&mut harness, Action::WorksheetFormat);
    let comma = harness.get_by_label("Comma").rect().center();
    click(&mut harness, comma);
    perform(&mut harness, Action::Deselect);
    click_page(&mut harness, pos2(72.0, 72.0));
    type_text(&mut harness, "\"Costs 2.50, or $x = 1.5$.");
    press(&mut harness, Key::Escape);
    click_page(&mut harness, pos2(72.0, 120.0));
    perform(&mut harness, Action::InsertPlot);
    type_text(&mut harness, "x^2 for x in 0..1");
    press(&mut harness, Key::Escape);
    calculate(&mut harness);
    // A text's own words stay as they were typed.
    let text = drawn_in(&harness, 0);
    assert!(text.contains("2.50,") && text.contains("1,5."), "{text}");
    let plot = drawn_in(&harness, 1);
    assert!(plot.contains(',') && !plot.contains('.'), "{plot}");
    if let Some(dir) = std::env::var_os("MATHGUI_SCREENSHOTS") {
        for formula in [
            "f(a, b) := a^1.5 + [1.5, 2.25; 3, 4.125]*b",
            "x := f(2.5, 0.75) =",
            "y := 1,5",
            "Z := (3.5 - 4.25i) Ω = ∠",
            "I := [1.5, 2.5; 3, 4] mA =",
        ] {
            let y = 480.0 + 72.0 * (regions(&harness).len() - 2) as f32;
            click_page(&mut harness, pos2(72.0, y));
            type_text(&mut harness, formula);
            press(&mut harness, Key::Escape);
        }
        calculate(&mut harness);
        let picture = harness.render().expect("a picture");
        let path = std::path::PathBuf::from(dir).join("decimal-comma.png");
        picture.save(path).expect("written");
    }
}

/// Exports as SVG from the window: the name suggested, and the file.
fn export_svg(harness: &mut Harness<'_, App>, name: &str) -> (String, String) {
    let dir = scratch(name);
    harness.state_mut().set_dialogs(Box::new(Dialogs {
        export: Some(dir.clone()),
        ..Dialogs::default()
    }));
    perform(harness, Action::ExportSvg);
    calculate(harness);
    let files = std::fs::read_dir(&dir).expect("the directory");
    let paths: Vec<_> = files.map(|file| file.expect("a file").path()).collect();
    assert_eq!(paths.len(), 1, "{paths:?}");
    let svg = std::fs::read_to_string(&paths[0]).expect("read");
    if let Some(pictures) = std::env::var_os("MATHGUI_SCREENSHOTS") {
        let to = std::path::PathBuf::from(pictures).join(format!("{name}.svg"));
        std::fs::write(to, &svg).expect("written");
    }
    let file = paths[0].file_name().expect("a name").to_string_lossy();
    let _ = std::fs::remove_dir_all(dir);
    (file.into_owned(), svg)
}

/// `svg` as a program that shows SVG files reads it.
fn read_svg(svg: &str) -> usvg::Tree {
    usvg::Tree::from_str(svg, &usvg::Options::default()).expect("an SVG file")
}

#[test]
fn the_regions_selected_are_exported_as_svg_cropped() {
    let mut harness = window_with(&[
        (72.0, 72.0, "x := sqrt(2)/3 ="),
        (72.0, 160.0, "y := 5"),
        (72.0, 1300.0, "z := 1"),
    ]);
    calculate(&mut harness);
    let region = harness.state().sheet().region_rect(0).expect("drawn");
    click(&mut harness, region.left_center() - vec2(4.0, 0.0));
    assert_eq!(selected(&harness), [0]);
    let (name, svg) = export_svg(&mut harness, "svg-regions");
    assert_eq!(name, "sheet.svg");
    let tree = read_svg(&svg);
    assert!((tree.size().width() - region.width() - 4.0).abs() < 1.0);
    assert!((tree.size().height() - region.height() - 4.0).abs() < 1.0);
    // Its ink is inside, and there is nothing behind it.
    let ink = tree.root().abs_stroke_bounding_box();
    assert!(ink.left() >= 0.0 && ink.right() <= tree.size().width());
    assert!(ink.top() >= 0.0 && ink.bottom() <= tree.size().height());
    assert!(!svg.contains("#ffffff"));
    // The outlines go without fonts, and each is there once: the 3 in the formula and the result.
    assert!(!svg.contains("<text"));
    let ids: Vec<&str> = svg
        .split("<path id=\"")
        .skip(1)
        .map(|rest| &rest[..17])
        .collect();
    let mut once = ids.clone();
    once.sort_unstable();
    once.dedup();
    assert_eq!(ids.len(), once.len());
}

#[test]
fn without_a_selection_the_page_in_sight_is_exported_as_svg() {
    let mut harness = window_with(&TWO_PAGES);
    harness.run_steps(3);
    let (name, svg) = export_svg(&mut harness, "svg-page");
    assert_eq!(name, "sheet-page-1.svg");
    let size = read_svg(&svg).size();
    assert_eq!((size.width(), size.height()), (794.0, 1123.0));
    // On white paper.
    assert!(svg.contains("fill=\"#ffffff\""));
}

#[test]
fn an_svg_file_has_the_guides_pages_with_links_and_escaped_text() {
    let mut harness = window();
    let mut sheet = guide();
    sheet.set_header(
        Slot {
            edge: Edge::Header,
            side: Side::Left,
        },
        "a & <b>",
    );
    harness.state_mut().set_dialogs(Box::<Dialogs>::default());
    let dir = scratch("svg-guide-file");
    let path = dir.join("a & b.mgw");
    std::fs::write(&path, sheet.write()).expect("written");
    harness.state_mut().open(&path);
    calculate(&mut harness);
    let (name, svg) = export_svg(&mut harness, "svg-guide");
    assert_eq!(name, "a & b-page-1.svg");
    assert!(svg.contains("<title>a &amp; b"));
    assert!(read_svg(&svg).root().has_children());
    // The page in sight: that with the plots after scrolling there.
    let plot = harness.state().sheet().worksheet().regions.iter();
    let plot = plot.filter(|r| matches!(r.content, Content::Plot(_)));
    let y = plot.map(|r| r.y).reduce(f32::min).expect("a plot");
    let page = harness.state().sheet().worksheet().page_of(y);
    let by = harness.state().sheet().on_screen(pos2(72.0, y)).y - 300.0;
    harness.hover_at(pos2(500.0, 400.0));
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        source: egui::MouseWheelSource::Unknown,
        delta: vec2(0.0, -by),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(60);
    let (name, svg) = export_svg(&mut harness, "svg-plots");
    assert_eq!(name, format!("a & b-page-{}.svg", page + 1));
    assert!(svg.contains("<polyline"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn pictures_are_in_an_svg_file_as_they_are() {
    let picture = |format, data: Vec<u8>| Picture {
        width: 160.0,
        height: 80.0,
        format,
        data: data.into(),
    };
    let pieces = [(Format::Png, png(2, 1)), (Format::Svg, SVG.into())]
        .map(|(format, data)| picture(format, data));
    let at = Rect::from_min_size(pos2(0.0, 0.0), vec2(160.0, 80.0));
    let pieces: Vec<Piece<'_>> = pieces.iter().map(|p| Piece::Picture(at, p)).collect();
    let svg = mathgui::svg::write("", at, None, &pieces);
    assert!(svg.contains("data:image/png;base64,") && svg.contains("data:image/svg+xml;base64,"));
    assert_eq!(read_svg(&svg).root().children().len(), 2);
}
