//! Worksheet files, the order regions are evaluated in, and the report of `mathgui eval`,
//! checked against the golden files in `tests/golden`.

use std::path::Path;
use std::sync::Arc;

use mathgui_core::headers::{Edge, Side, Slot};
use mathgui_core::look::{DecimalMark, Look, Powers, ResultFormat, Rounding};
use mathgui_core::pages::{Margins, PageSize};
use mathgui_core::typeset::ImaginaryUnit;
use mathgui_core::worksheet::{Content, FileError, Format, Highlight, Picture, Region, Worksheet};
use proptest::prelude::*;

fn read(text: &str) -> Result<Worksheet, FileError> {
    Worksheet::read(text)
}

#[test]
fn reads_regions_and_writes_them_back() {
    let text = "# mathgui 1\n@math 72,72\nf(x) := x^2 + 1\n@text 300,72.5\nNotes\n\n@@ here\n\n@math 72,120\n";
    let worksheet = read(text).expect("a worksheet");
    assert_eq!(
        worksheet.regions,
        [
            Region {
                rounding: None,
                powers: None,
                highlight: None,
                x: 72.0,
                y: 72.0,
                content: Content::Math("f(x) := x^2 + 1".into())
            },
            Region {
                rounding: None,
                powers: None,
                highlight: None,
                x: 300.0,
                y: 72.5,
                content: Content::Text("Notes\n\n@ here".into())
            },
            Region {
                rounding: None,
                powers: None,
                highlight: None,
                x: 72.0,
                y: 120.0,
                content: Content::Math(String::new())
            },
        ]
    );
    assert_eq!(
        worksheet.write(),
        "# mathgui 1\n@math 72,72\nf(x) := x^2 + 1\n@text 300,72.5\nNotes\n\n@@ here\n@math 72,120\n"
    );
}

#[test]
fn says_why_a_file_is_not_a_worksheet() {
    let cases = [
        (
            "",
            1,
            "not a MathGUI worksheet (it begins with # mathgui 1)",
        ),
        (
            "# mathgui 2\n",
            1,
            "a newer version of MathGUI made this worksheet",
        ),
        ("# mathgui 1\nx := 1\n", 2, "text outside a region"),
        (
            "# mathgui 1\n@chart 1,2\n",
            2,
            "@chart is not a kind of region",
        ),
        ("# mathgui 1\n@math\n", 2, "a region without its place, x,y"),
        ("# mathgui 1\n@math 1;2\n", 2, "1;2 is not a place, x,y"),
        ("# mathgui 1\n@math 1,inf\n", 2, "1,inf is not a place, x,y"),
        (
            "# mathgui 1\n@math 1,2 big\n",
            2,
            "big is not how results are rounded (6 digits or 2 decimals)",
        ),
        (
            "# mathgui 1\n@math 1,2\na\nb\n",
            2,
            "a math region holds one line",
        ),
        (
            "# mathgui 1\n@picture 1,2\n",
            2,
            "a picture without its size, WxH",
        ),
        (
            "# mathgui 1\n@picture 1,2 0x5 png\nAAAA\n",
            2,
            "0x5 is not a size, WxH",
        ),
        (
            "# mathgui 1\n@picture 1,2 5x5\nAAAA\n",
            2,
            "a picture without its format",
        ),
        (
            "# mathgui 1\n@picture 1,2 5x5 gif\nAAAA\n",
            2,
            "gif is not a picture format (png, jpeg, or svg)",
        ),
        (
            "# mathgui 1\n@picture 1,2 5x5 png\n",
            2,
            "a picture without its data",
        ),
        (
            "# mathgui 1\n@picture 1,2 5x5 png\nno base64!\n",
            2,
            "the picture's data is not Base64",
        ),
    ];
    for (text, line, message) in cases {
        assert_eq!(
            read(text),
            Err(FileError {
                line,
                message: message.into()
            }),
            "{text}"
        );
    }
}

#[test]
fn evaluates_top_to_bottom_then_left_to_right() {
    let text = "# mathgui 1\n@math 200,10\nb := a + 1\n@math 10,50\nb =\n@math 10,10\na := 1\n";
    assert_eq!(read(text).expect("a worksheet").order(), [2, 0, 1]);
    assert_eq!(
        read(text).expect("a worksheet").report(),
        "a := 1\nb := a + 1\nb = 2\n"
    );
}

#[test]
fn says_when_a_definition_comes_too_late() {
    let text = "# mathgui 1\n@math 10,10\nx + 1 =\n@math 10,50\nx := 1\n";
    assert_eq!(
        read(text).expect("a worksheet").report(),
        "x + 1 =  error: x is defined only further down\nx := 1\n"
    );
}

/// Each `tests/golden/*.mgw` reported as its `.out` file says; with `MATHGUI_BLESS=1`, the
/// `.out` files are written instead.
#[test]
fn golden_files() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let bless = std::env::var_os("MATHGUI_BLESS").is_some();
    let mut checked = 0;
    for entry in std::fs::read_dir(&dir).expect("tests/golden") {
        let path = entry.expect("an entry").path();
        if path.extension().is_none_or(|e| e != "mgw") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a worksheet file");
        let report = read(&text)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
            .report();
        let out = path.with_extension("out");
        if bless {
            std::fs::write(&out, &report).expect("written");
        } else {
            let expected = std::fs::read_to_string(&out).unwrap_or_default();
            assert_eq!(report, expected, "{}", path.display());
        }
        checked += 1;
    }
    assert!(checked > 0, "no golden files in {}", dir.display());
}

#[test]
fn a_formula_highlighted_says_so_after_its_place() {
    let text = "# mathgui 1
@math 72,72 highlight
a := 1
@math 72,120 2 decimals scientific highlight red
a =
@math 72,168
a =
";
    let worksheet = Worksheet::read(text).expect("a worksheet");
    let highlighted: Vec<Option<Highlight>> =
        worksheet.regions.iter().map(|r| r.highlight).collect();
    assert_eq!(
        highlighted,
        [Some(Highlight::Yellow), Some(Highlight::Red), None]
    );
    assert_eq!(worksheet.write(), text);
    for wrong in [
        "@math 72,72 highlight 2 decimals\n1",
        "@math 72,72 highlight highlight\n1",
        "@math 72,72 highlight pink\n1",
        "@math 72,72 2 decimals red\n1",
        "@text 72,72 highlight\n1",
    ] {
        let error = Worksheet::read(&format!("# mathgui 1\n{wrong}")).expect_err(wrong);
        assert!(error.message.contains("no meaning here"), "{error}");
    }
}

#[test]
fn a_picture_keeps_its_bytes_in_lines_of_base64() {
    let data: Vec<u8> = (0..=255).collect();
    let worksheet = Worksheet {
        regions: vec![Region {
            rounding: None,
            powers: None,
            highlight: None,
            x: 72.0,
            y: 120.0,
            content: Content::Picture(Picture {
                width: 240.0,
                height: 160.5,
                format: Format::Png,
                data: data.clone().into(),
            }),
        }],
        ..Worksheet::default()
    };
    let text = worksheet.write();
    let mut lines = text.lines().skip(1);
    assert_eq!(lines.next(), Some("@picture 72,120 240x160.5 png"));
    let data_lines: Vec<&str> = lines.collect();
    // 256 bytes are 344 characters of Base64: four full lines and one of 40.
    let lengths: Vec<usize> = data_lines.iter().map(|l| l.len()).collect();
    assert_eq!(lengths, [76, 76, 76, 76, 40]);
    assert_eq!(read(&text), Ok(worksheet));
}

#[test]
fn a_picture_format_is_told_by_how_its_file_begins() {
    assert_eq!(
        Format::sniff(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"),
        Some(Format::Png)
    );
    assert_eq!(Format::sniff(&[0xFF, 0xD8, 0xFF, 0xE0]), Some(Format::Jpeg));
    let svg =
        "<?xml version=\"1.0\"?>\n<!-- a drawing -->\n<svg xmlns=\"http://www.w3.org/2000/svg\"/>";
    assert_eq!(Format::sniff(svg.as_bytes()), Some(Format::Svg));
    assert_eq!(Format::sniff(b"GIF89a"), None);
    assert_eq!(Format::sniff(b"x := 1"), None);
}

#[test]
fn the_pages_come_before_the_regions() {
    let text =
        "# mathgui 1\n@page letter\n@margins wide\n@break 2\n@break 5\n@math 72,72\nx := 1\n";
    let worksheet = read(text).expect("a worksheet");
    assert_eq!(worksheet.page_size, PageSize::Letter);
    assert_eq!(worksheet.margins, Margins::Wide);
    // From 0 here, from 1 in the file.
    assert_eq!(Vec::from_iter(worksheet.breaks.iter().copied()), [1, 4]);
    assert_eq!(worksheet.write(), text);
    for (line, message) in [
        ("@page a3", "a3 is not a page size (a4 or letter)"),
        ("@page", " is not a page size (a4 or letter)"),
        ("@margins 72", "72 are no margins (narrow, normal, or wide)"),
        (
            "@results 0 digits",
            "0 digits is not how results are rounded (6 digits or 2 decimals)",
        ),
        ("@results 2 decimals x", "x has no meaning here"),
        ("@imaginary k", "k is not the imaginary unit (i or j)"),
        ("@units red", "red is not how units look (muted or plain)"),
        ("@break 1", "1 is not a page after the first"),
        ("@break 2 3", "3 has no meaning here"),
        (
            "@header top x",
            "top is not a side (left, center, or right)",
        ),
        ("@footer", " is not a side (left, center, or right)"),
    ] {
        let error = read(&format!("# mathgui 1\n{line}\n")).expect_err(line);
        assert_eq!((error.line, error.message.as_str()), (2, message));
    }
}

#[test]
fn a_formula_can_round_its_result_as_no_other() {
    let text = "# mathgui 1\n@results 4 digits prefixes\n@math 0,0 2 decimals\n12300 N =\n\
                @math 0,40\n12300 N =\n";
    let worksheet = read(text).expect("a worksheet");
    assert_eq!(worksheet.write(), text);
    let report = worksheet.report();
    let results: Vec<&str> = report
        .lines()
        .filter_map(|l| l.split(" = ").nth(1))
        .collect();
    assert_eq!(results, ["12.30 kN", "12.3 kN"]);
    for line in ["@math 0,0 2", "@math 0,0 x digits", "@math 0,0 2 digits x"] {
        assert!(
            read(&format!("# mathgui 1\n{line}\n1 =\n")).is_err(),
            "{line}"
        );
    }
}

#[test]
fn a_formula_can_have_powers_of_ten_as_no_other() {
    let text = "# mathgui 1\n@results 6 digits scientific\n@math 0,0 automatic\n3910 =\n\
                @math 0,40 2 decimals engineering\n39100 =\n@math 0,80 plain\n25e9 =\n\
                @math 0,120\n[3910, 5] =\n";
    let worksheet = read(text).expect("a worksheet");
    assert_eq!(worksheet.write(), text);
    let report = worksheet.report();
    let results: Vec<&str> = report
        .lines()
        .filter_map(|l| l.split(" = ").nth(1))
        .collect();
    assert_eq!(results, ["3910", "39.10e3", "25000000000", "[3.91e3, 5]"]);
    for line in ["scientific x", "scientific 2 digits", "2 digits x", "never"] {
        assert!(
            read(&format!("# mathgui 1\n@math 0,0 {line}\n1 =\n")).is_err(),
            "{line}"
        );
    }
}

/// Regions as the app makes them: a formula without spaces around it, a text without
/// empty lines at its end.
fn regions() -> impl Strategy<Value = Region> {
    let place = (0u16..2000, 0u16..2000).prop_map(|(x, y)| (f32::from(x) / 2.0, f32::from(y)));
    let line = "[@a-z :=+()0-9]{0,12}";
    let content = prop_oneof![
        line.prop_map(|l| Content::Math(l.trim().to_owned())),
        prop::collection::vec(line, 0..4).prop_map(|lines| {
            let text = lines.join("\n");
            Content::Text(text.trim_end().to_owned())
        }),
        (
            1u16..2000,
            1u16..2000,
            prop::collection::vec(any::<u8>(), 1..200)
        )
            .prop_map(|(w, h, data)| Content::Picture(Picture {
                width: f32::from(w) / 4.0,
                height: f32::from(h) / 4.0,
                format: Format::Jpeg,
                data: Arc::from(data),
            })),
    ];
    let own = (
        prop::option::of(roundings()),
        prop::option::of(powers()),
        prop::option::of(prop::sample::select(&Highlight::ALL[..])),
    );
    (place, content, own).prop_map(|((x, y), content, (rounding, powers, highlight))| {
        // Only formulas have them.
        let math = matches!(content, Content::Math(_));
        Region {
            x,
            y,
            rounding: rounding.filter(|_| math),
            powers: powers.filter(|_| math),
            highlight: highlight.filter(|_| math),
            content,
        }
    })
}

fn roundings() -> impl Strategy<Value = Rounding> {
    prop_oneof![
        (1u8..=15).prop_map(Rounding::Digits),
        (0u8..=15).prop_map(Rounding::Decimals),
    ]
}

fn powers() -> impl Strategy<Value = Powers> {
    prop::sample::select(&Powers::ALL)
}

fn looks() -> impl Strategy<Value = Look> {
    let imaginary = prop::sample::select(&ImaginaryUnit::ALL);
    let decimal = prop::sample::select(&DecimalMark::ALL);
    (
        roundings(),
        powers(),
        any::<[bool; 2]>(),
        imaginary,
        decimal,
    )
        .prop_map(
            |(rounding, powers, [prefixes, muted_units], imaginary, decimal)| Look {
                results: ResultFormat {
                    rounding,
                    powers,
                    prefixes,
                },
                imaginary,
                decimal,
                muted_units,
            },
        )
}

fn slots() -> impl Strategy<Value = Slot> {
    let edge = prop::sample::select(&Edge::ALL);
    let side = prop::sample::select(&Side::ALL);
    (edge, side).prop_map(|(edge, side)| Slot { edge, side })
}

proptest! {
    #[test]
    fn written_worksheets_read_back_the_same(
        regions in prop::collection::vec(regions(), 0..6),
        breaks in prop::collection::btree_set(1usize..20, 0..4),
        letter in any::<bool>(),
        margins in prop::sample::select(&Margins::ALL),
        look in looks(),
        headers in prop::collection::btree_map(slots(), "[@a-z*{}] ?[@a-z*{}]", 0..6),
    ) {
        let page_size = if letter { PageSize::Letter } else { PageSize::A4 };
        let worksheet = Worksheet { page_size, margins, look, breaks, headers, regions };
        prop_assert_eq!(read(&worksheet.write()), Ok(worksheet));
    }
}
