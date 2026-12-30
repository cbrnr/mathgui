//! Pages: what page breaks, space and another page size move, and that they change neither
//! the order regions are evaluated in nor what begins after a page break.

use mathgui_core::pages::PageSize;
use mathgui_core::worksheet::{Content, Region, Worksheet};
use proptest::prelude::*;

/// A page of A4.
const PAGE: f32 = 1120.0;

fn worksheet(breaks: &[usize], lines: &[f32]) -> Worksheet {
    let region = |&y: &f32| Region {
        rounding: None,
        powers: None,
        highlight: false,
        x: 72.0,
        y,
        content: Content::Math("x".into()),
    };
    Worksheet {
        breaks: breaks.iter().copied().collect(),
        regions: lines.iter().map(region).collect(),
        ..Worksheet::default()
    }
}

fn lines(worksheet: &Worksheet) -> Vec<f32> {
    worksheet.regions.iter().map(|r| r.y).collect()
}

fn breaks(worksheet: &Worksheet) -> Vec<usize> {
    worksheet.breaks.iter().copied().collect()
}

#[test]
fn pages_are_whole_steps_of_the_grid_long_and_fit_the_paper() {
    for size in PageSize::ALL {
        assert_eq!(size.length() % 8.0, 0.0);
        assert!((0.0..8.0).contains(&(size.height() - size.length())));
        let (width, height) = size.paper();
        assert!((size.width() * 0.75 - width).abs() < 0.5);
        assert!((size.height() * 0.75 - height).abs() < 0.5);
    }
}

#[test]
fn a_page_break_moves_the_rest_of_its_page_to_a_new_one() {
    let mut sheet = worksheet(&[], &[72.0, 200.0, 240.0, PAGE + 80.0]);
    assert_eq!(sheet.insert_break(200.0, 72.0), 1);
    // The page that followed follows still, as it was.
    let after = [72.0, PAGE + 72.0, PAGE + 112.0, 2.0 * PAGE + 80.0];
    assert_eq!(lines(&sheet), after);
    assert_eq!(breaks(&sheet), [1]);
    sheet.remove_break(1, PAGE + 72.0 - 200.0, None);
    assert_eq!(lines(&sheet), [72.0, 200.0, 240.0, PAGE + 80.0]);
    assert_eq!(breaks(&sheet), []);
}

#[test]
fn a_page_break_below_everything_on_its_page_moves_nothing() {
    let mut sheet = worksheet(&[], &[72.0, PAGE + 80.0]);
    sheet.insert_break(200.0, 72.0);
    assert_eq!(lines(&sheet), [72.0, PAGE + 80.0]);
    // Another makes room for an empty page.
    sheet.insert_break(200.0, 72.0);
    assert_eq!(lines(&sheet), [72.0, 2.0 * PAGE + 80.0]);
    assert_eq!(breaks(&sheet), [1, 2]);
    // One taken away alone moves nothing.
    sheet.remove_break(2, 0.0, Some((2.0 * PAGE, 0.0)));
    assert_eq!(lines(&sheet), [72.0, 2.0 * PAGE + 80.0]);
    assert_eq!(breaks(&sheet), [1]);
}

#[test]
fn what_does_not_fit_before_a_page_break_stays_as_the_break_goes() {
    let mut sheet = worksheet(
        &[1],
        &[1000.0, PAGE + 72.0, PAGE + 120.0, 2.0 * PAGE + 80.0],
    );
    sheet.remove_break(1, 160.0, Some((PAGE + 120.0, 48.0)));
    assert_eq!(
        lines(&sheet),
        [1000.0, 1032.0, PAGE + 72.0, 2.0 * PAGE + 80.0]
    );
    assert_eq!(breaks(&sheet), []);
}

#[test]
fn space_moves_what_is_before_the_next_page_break_only() {
    let mut sheet = worksheet(&[1], &[72.0, 1080.0, PAGE + 80.0]);
    sheet.move_below(1000.0, 24.0, None);
    assert_eq!(lines(&sheet), [72.0, 1104.0, PAGE + 80.0]);
    // Past the page's end it needs another page before the break.
    sheet.move_below(1000.0, 24.0, None);
    assert_eq!(lines(&sheet), [72.0, 1128.0, 2.0 * PAGE + 80.0]);
    assert_eq!(breaks(&sheet), [2]);
    // And no longer.
    sheet.move_below(1000.0, -24.0, None);
    assert_eq!(lines(&sheet), [72.0, 1104.0, PAGE + 80.0]);
    assert_eq!(breaks(&sheet), [1]);
}

#[test]
fn the_insertion_point_needs_its_page_too() {
    let mut sheet = worksheet(&[1], &[72.0, PAGE + 80.0]);
    sheet.move_below(1112.0, 24.0, Some((1112.0, 1136.0)));
    assert_eq!(lines(&sheet), [72.0, 2.0 * PAGE + 80.0]);
    sheet.move_below(1136.0, -24.0, Some((1136.0, 1112.0)));
    assert_eq!(lines(&sheet), [72.0, PAGE + 80.0]);
}

#[test]
fn another_page_size_keeps_what_follows_a_break_at_its_pages_top() {
    let mut sheet = worksheet(&[1, 2], &[72.0, 1100.0, PAGE + 80.0, 2.0 * PAGE + 72.0]);
    let before = sheet.clone();
    sheet.set_page_size(PageSize::Letter);
    // The line at 1100 is on a second page now.
    let letter = PageSize::Letter.length();
    let after = [72.0, 1100.0, 2.0 * letter + 80.0, 3.0 * letter + 72.0];
    assert_eq!(lines(&sheet), after);
    assert_eq!(breaks(&sheet), [2, 3]);
    sheet.set_page_size(PageSize::A4);
    assert_eq!(sheet, before);
}

/// Worksheets on the grid, over a few pages.
fn worksheets() -> impl Strategy<Value = Worksheet> {
    let lines = proptest::collection::vec(0..700i32, 0..10);
    let breaks = proptest::collection::btree_set(1..6usize, 0..4);
    (lines, breaks).prop_map(|(lines, breaks)| {
        let lines: Vec<f32> = lines.into_iter().map(|y| y as f32 * 8.0).collect();
        worksheet(&Vec::from_iter(breaks), &lines)
    })
}

/// Which page break each region is after, counted from 0 for none.
fn stretches(worksheet: &Worksheet) -> Vec<usize> {
    let after = |r: &Region| worksheet.breaks.range(..=worksheet.page_of(r.y)).count();
    worksheet.regions.iter().map(after).collect()
}

/// Where the regions after the last page break are on its page and those that follow.
fn at_the_end(worksheet: &Worksheet) -> Vec<f32> {
    let Some(&last) = worksheet.breaks.last() else {
        return Vec::new();
    };
    let top = worksheet.page_top(last);
    lines(worksheet)
        .into_iter()
        .filter(|&y| y >= top)
        .map(|y| y - top)
        .collect()
}

proptest! {
    #[test]
    fn inserting_space_changes_no_order_and_nothing_after_the_next_break(
        sheet in worksheets(), at in 0..700i32, steps in 1..200i32
    ) {
        let (at, by) = (at as f32 * 8.0, steps as f32 * 8.0);
        let mut after = sheet.clone();
        after.move_below(at, by, None);
        prop_assert_eq!(after.order(), sheet.order());
        prop_assert_eq!(stretches(&after), stretches(&sheet));
        if sheet.below(at).end.is_finite() {
            prop_assert_eq!(at_the_end(&after), at_the_end(&sheet));
        }
    }

    #[test]
    fn a_page_break_changes_no_order_and_can_be_taken_back(
        sheet in worksheets(), at in 9..700i32
    ) {
        let at = at as f32 * 8.0;
        let offset = at - sheet.page_top(sheet.page_of(at));
        prop_assume!(offset >= 72.0);
        let mut after = sheet.clone();
        let page = after.insert_break(at, 72.0);
        prop_assert_eq!(after.order(), sheet.order());
        prop_assert!(after.breaks.contains(&page));
        let rest = at..sheet.page_top(page);
        let added = sheet.breaks.contains(&page) || lines(&sheet).iter().any(|y| rest.contains(y));
        let top = after.page_top(page);
        after.remove_break(page, top + 72.0 - at, (!added).then_some((top, 0.0)));
        prop_assert_eq!(after, sheet);
    }

    #[test]
    fn another_page_size_changes_no_order_and_keeps_the_breaks(sheet in worksheets()) {
        let mut after = sheet.clone();
        after.set_page_size(PageSize::Letter);
        prop_assert_eq!(after.order(), sheet.order());
        prop_assert_eq!(stretches(&after), stretches(&sheet));
    }
}
