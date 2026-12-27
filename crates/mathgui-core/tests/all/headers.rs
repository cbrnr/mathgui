//! Headers and footers: their fields, and how the file keeps them.

use mathgui_core::headers::{Edge, Field, Side, Slot, Values, filled};
use mathgui_core::markdown::Inline;
use mathgui_core::worksheet::Worksheet;

const VALUES: Values<'_> = Values {
    page: 3,
    pages: 12,
    title: "beam_*v2* {page}",
    date: "2026-12-27",
};

fn plain(text: &str) -> Inline {
    Inline::Text {
        text: text.into(),
        bold: false,
        italic: false,
    }
}

#[test]
fn fields_are_filled_in() {
    let shown = |text| filled(text, &VALUES);
    assert_eq!(shown("{page} / {pages}"), [plain("3 / 12")]);
    assert_eq!(shown("- {page} -"), [plain("- 3 -")]);
    // A title is no Markdown and has no fields.
    assert_eq!(
        shown("{title}, {date}"),
        [plain("beam_*v2* {page}, 2026-12-27")]
    );
    // What isn't a field stays as it is.
    assert_eq!(shown("{{page}} {Page} {"), [plain("{3} {Page} {")]);
    let bold = Inline::Text {
        text: "3".into(),
        bold: true,
        italic: false,
    };
    assert_eq!(shown("**{page}**"), [bold]);
    assert_eq!(shown("`{page}`"), [Inline::Code("{page}".into())]);
}

#[test]
fn the_file_has_a_line_for_each_text() {
    let text =
        "# mathgui 1\n@header left {title}\n@footer center {page} / {pages}\n@math 72,72\nx := 1\n";
    let mut worksheet = Worksheet::read(text).expect("a worksheet");
    let slot = Field::Page.home();
    assert_eq!(worksheet.headers[&slot], "{page} / {pages}");
    assert_eq!(worksheet.write(), text);
    assert_eq!(worksheet.report(), "x := 1\n");
    worksheet.set_header(slot, " \n");
    let right = Slot {
        edge: Edge::Header,
        side: Side::Right,
    };
    // One line, whatever is pasted.
    worksheet.set_header(right, "a\nb");
    let after = "# mathgui 1\n@header left {title}\n@header right a b\n@math 72,72\nx := 1\n";
    assert_eq!(worksheet.write(), after);
}
