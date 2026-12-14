//! The Markdown subset of text regions: headings, emphasis, code, lists, links and inline
//! math.

use mathgui_core::markdown::{Block, Inline, Marker, inlines, parse};
use proptest::prelude::*;

fn text(text: &str, bold: bool, italic: bool) -> Inline {
    Inline::Text {
        text: text.into(),
        bold,
        italic,
    }
}

fn plain(t: &str) -> Inline {
    text(t, false, false)
}

#[test]
fn each_line_is_a_block() {
    assert_eq!(
        parse("# Title\nfirst\n\n- one\n2. two\n#### not a heading"),
        [
            Block::Heading {
                level: 1,
                line: vec![plain("Title")]
            },
            Block::Line(vec![plain("first")]),
            Block::Blank,
            Block::Item {
                marker: Marker::Bullet,
                line: vec![plain("one")]
            },
            Block::Item {
                marker: Marker::Number("2.".into()),
                line: vec![plain("two")]
            },
            Block::Line(vec![plain("#### not a heading")]),
        ]
    );
}

#[test]
fn emphasis_is_bold_or_italic() {
    assert_eq!(
        inlines("a **b** *c* ***d***"),
        [
            plain("a "),
            text("b", true, false),
            plain(" "),
            text("c", false, true),
            plain(" "),
            text("d", true, true),
        ]
    );
    assert_eq!(
        inlines("_e_ __f__"),
        [text("e", false, true), plain(" "), text("f", true, false)]
    );
}

#[test]
fn marks_without_a_partner_are_characters() {
    assert_eq!(inlines("2 * 3 = 6"), [plain("2 * 3 = 6")]);
    assert_eq!(inlines("**open"), [plain("**open")]);
    // Inside a word, _ is part of it.
    assert_eq!(inlines("v_max and x_1"), [plain("v_max and x_1")]);
}

#[test]
fn code_math_and_links_are_their_own_parts() {
    assert_eq!(
        inlines("Area `A` is $A = π*r^2$, see [docs](https://example.org)."),
        [
            plain("Area "),
            Inline::Code("A".into()),
            plain(" is "),
            Inline::Math("A = π*r^2".into()),
            plain(", see "),
            Inline::Link {
                text: "docs".into(),
                url: "https://example.org".into()
            },
            plain("."),
        ]
    );
    // Code and math keep their stars.
    assert_eq!(inlines("$a*b*c$"), [Inline::Math("a*b*c".into())]);
}

#[test]
fn a_backslash_makes_a_mark_plain() {
    assert_eq!(
        inlines(r"costs \$5 and \*not\*"),
        [plain("costs $5 and *not*")]
    );
    // A single dollar sign is one.
    assert_eq!(inlines("5$"), [plain("5$")]);
}

proptest! {
    /// Any line reads without losing its letters.
    #[test]
    fn any_line_keeps_its_letters(line in "[a-z *_`$\\[\\]()#\\\\-]{0,30}") {
        let letters = |s: &str| s.chars().filter(char::is_ascii_lowercase).collect::<String>();
        let parsed = inlines(&line);
        let kept: String = parsed
            .iter()
            .map(|inline| match inline {
                Inline::Text { text, .. } | Inline::Code(text) | Inline::Math(text) => {
                    letters(text)
                }
                Inline::Link { text, url } => letters(text) + &letters(url),
            })
            .collect();
        prop_assert_eq!(kept, letters(&line));
    }
}
