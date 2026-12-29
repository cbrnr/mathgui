//! The import of `.mcdx` files, on small files made here.

use std::io::{Cursor, Write};

use mathgui_core::mcdx::{self, Import, Measured};
use mathgui_core::worksheet::{Content, Format};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

/// A zip of the parts given.
fn zipped(parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in parts {
        zip.start_file(*name, SimpleFileOptions::default())
            .expect("a part");
        zip.write_all(data).expect("written");
    }
    zip.finish().expect("a zip").into_inner()
}

/// A file with the regions given, and further parts.
fn file(regions: &str, parts: &[(&str, &[u8])]) -> Vec<u8> {
    let worksheet = format!(
        r#"<worksheet xmlns="http://schemas.mathsoft.com/worksheet50"
            xmlns:ml="http://schemas.mathsoft.com/math50"><regions>{regions}</regions></worksheet>"#
    );
    let mut all = vec![("mathcad/worksheet.xml", worksheet.as_bytes())];
    all.extend_from_slice(parts);
    zipped(&all)
}

fn region(left: u32, top: u32, content: &str) -> String {
    format!(
        r#"<region left="{left}" top="{top}" actualWidth="200" actualHeight="20">{content}</region>"#
    )
}

fn math(top: u32, formula: &str) -> String {
    region(0, top, &format!("<math>{formula}</math>"))
}

fn id(name: &str) -> String {
    format!(r#"<ml:id labels="VARIABLE">{name}</ml:id>"#)
}

fn unit(name: &str) -> String {
    format!(r#"<ml:id labels="UNIT">{name}</ml:id>"#)
}

fn real(n: &str) -> String {
    format!("<ml:real>{n}</ml:real>")
}

fn apply(operator: &str, args: &[String]) -> String {
    format!("<ml:apply><ml:{operator}/>{}</ml:apply>", args.concat())
}

fn call(function: &str, args: &[String]) -> String {
    let args = match args {
        [one] => one.clone(),
        many => format!("<ml:sequence>{}</ml:sequence>", many.concat()),
    };
    format!("<ml:apply>{function}{args}</ml:apply>")
}

fn define(left: &str, right: &str) -> String {
    format!("<ml:define>{left}{right}</ml:define>")
}

fn shown(expr: &str, unit: &str) -> String {
    format!("<ml:eval>{expr}<ml:unitOverride>{unit}</ml:unitOverride></ml:eval>")
}

fn import(data: &[u8]) -> Import {
    mcdx::read(data, &|_| None).expect("imported")
}

/// The report of what a file with these formulas gives, each below the one before.
fn report(formulas: &[String]) -> String {
    let regions: String = formulas
        .iter()
        .enumerate()
        .map(|(i, f)| math(40 * i as u32, f))
        .collect();
    import(&file(&regions, &[])).worksheet.report()
}

#[test]
fn names_units_and_display_units_are_translated() {
    let subscripted =
        r#"<ml:id labels="VARIABLE"><Span>i<Subscript>C,x</Subscript></Span></ml:id>"#;
    let out = report(&[
        define(subscripted, &apply("scale", &[real("2"), unit("A")])),
        define(&id("I"), &shown(subscripted, &unit("mA"))),
        define(
            &id("n"),
            &shown(
                &apply(
                    "scale",
                    &[real("2"), apply("pow", &[unit("s"), real("-1")])],
                ),
                &apply("div", &[real("1"), unit("min")]),
            ),
        ),
    ]);
    assert_eq!(
        out,
        "i_C_x := 2 A\nI := i_C_x = 2000 mA\nn := 2 s^-1 = 120 min^-1\n"
    );
}

#[test]
fn indexes_count_from_one_and_ranges_define_vectors() {
    let vector = format!(
        r#"<ml:matrix rows="3" cols="1">{}{}{}</ml:matrix>"#,
        real("0"),
        id("a"),
        id("a")
    );
    let element = |of: &str, at: String| apply("indexer", &[id(of), at]);
    let out = report(&[
        define(&id("a"), &apply("scale", &[real("2"), unit("s")])),
        define(&id("d"), &vector),
        define(
            &id("k"),
            &format!("<ml:range>{}{}</ml:range>", real("0"), real("2")),
        ),
        define(&element("t", id("k")), &element("d", id("k"))),
        define(
            &id("b"),
            &shown(&element("t", real("0")), "<ml:placeholder/>"),
        ),
    ]);
    assert!(out.contains("d := [0*a; a; a]\n"), "{out}");
    assert!(out.contains("t := [d[k + 1] for k in 0..2]\n"), "{out}");
    assert!(out.ends_with("b := t[1] = 0 s\n"), "{out}");
}

#[test]
fn a_program_of_ifs_is_a_piecewise_definition() {
    let case = |test: String, then: String| {
        format!("<ml:test>{test}</ml:test><ml:then><ml:program>{then}</ml:program></ml:then>")
    };
    let chain = apply(
        "lessOrEqual",
        &[apply("lessThan", &[real("0"), id("x")]), real("1")],
    );
    let program = format!(
        "<ml:if>{}<ml:elseif>{}</ml:elseif></ml:if>",
        case(apply("lessOrEqual", &[id("x"), real("0")]), real("0")),
        case(chain, id("x")),
    );
    let function = format!(
        "<ml:function>{}<ml:boundVars>{}</ml:boundVars></ml:function>",
        id("f"),
        id("x")
    );
    let out = report(&[define(&function, &program)]);
    assert_eq!(out, "f(x) := {0 if x <= 0; x if 0 < x <= 1}\n");
}

#[test]
fn an_equation_is_only_shown_and_what_is_not_supported_leaves_a_note() {
    let integral = format!(
        "<ml:apply><ml:integral/><ml:lambda><ml:boundVars>{}</ml:boundVars>{}</ml:lambda></ml:apply>",
        id("t"),
        id("t")
    );
    let regions = math(
        0,
        &apply("equal", &[id("U"), apply("mult", &[id("R"), id("I")])]),
    ) + &math(40, &define(&id("s"), &integral))
        + &math(80, &define(&id("v"), &integral));
    let import = import(&file(&regions, &[]));
    let texts: Vec<_> = import
        .worksheet
        .regions
        .iter()
        .map(|r| r.content.clone())
        .collect();
    assert_eq!(texts[0], Content::Text("$U = R*I$".into()));
    let note = Content::Text("**Not imported:** an integral without limits".into());
    assert_eq!(texts[1..], [note.clone(), note]);
    assert_eq!(
        import.summary().as_deref(),
        Some("\u{2022} an integral without limits (2 times)")
    );
}

#[test]
fn formulas_inside_a_text_are_regions_of_their_own_below_it() {
    let xaml = r#"<Section xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"><Paragraph FontWeight="Bold"><Run>Coil</Run></Paragraph><Paragraph><Run>With </Run><Run> </Run><Run>, find *X*.</Run></Paragraph></Section>"#;
    let package = zipped(&[("Xaml/Document.xaml", xaml.as_bytes())]);
    let relations = r#"<Relationships><Relationship Id="R1" Target="/mathcad/xaml/a.XamlPackage"/></Relationships>"#;
    // The formula's place counts each element's start and end, and each character.
    let inside = format!(
        r#"<regions><region text-caret-position="15"><math>{}</math></region></regions>"#,
        define(&id("L"), &apply("scale", &[real("150"), unit("mH")]))
    );
    let text = region(0, 0, &format!(r#"<text item-idref="R1">{inside}</text>"#));
    let mut import = import(&file(
        &text,
        &[
            ("mathcad/_rels/worksheet.xml.rels", relations.as_bytes()),
            ("mathcad/xaml/a.XamlPackage", &package),
        ],
    ));
    let measured = vec![
        Measured {
            width: 200.0,
            height: 40.0,
            baseline: 16.0
        };
        2
    ];
    mcdx::place(&mut import.worksheet, &measured);
    let [text, formula] = import.worksheet.regions.as_slice() else {
        panic!("{:?}", import.worksheet.regions);
    };
    assert_eq!(
        text.content,
        Content::Text("**Coil**\nWith $L := 150 mH$, find \\*X\\*.".into())
    );
    assert_eq!(formula.content, Content::Math("L := 150 mH".into()));
    assert!(formula.y - 16.0 >= text.y - 16.0 + 40.0);
}

#[test]
fn a_curve_over_a_range_variable_is_drawn_over_the_range() {
    let range = format!(
        "<ml:range><ml:sequence>{}{}</ml:sequence>{}</ml:range>",
        apply("scale", &[real("0"), unit("s")]),
        apply("scale", &[real("0.1"), unit("s")]),
        apply("scale", &[real("2"), unit("s")]),
    );
    let axis = |name: &str, formula: String| {
        format!(
            "<{name}><plotEquations><plotEquation><math>{formula}</math><math><ml:placeholder/></math></plotEquation></plotEquations></{name}>"
        )
    };
    let doubled = call(&id("f"), &[id("r")]);
    let plot = format!(
        "<plot><xyPlot><axes>{}{}</axes></xyPlot></plot>",
        axis("xAxis", id("r")),
        axis("yAxis", doubled)
    );
    let function = format!(
        "<ml:function>{}<ml:boundVars>{}</ml:boundVars></ml:function>",
        id("f"),
        id("x")
    );
    let regions = math(0, &define(&id("r"), &range))
        + &math(
            40,
            &define(&function, &apply("mult", &[real("2"), id("x")])),
        )
        + &region(0, 80, &plot);
    let worksheet = import(&file(&regions, &[])).worksheet;
    assert_eq!(
        worksheet.regions[0].content,
        Content::Math("r := 0 s..2 s step 0.1 s".into())
    );
    let Content::Plot(plot) = &worksheet.regions[2].content else {
        panic!("{:?}", worksheet.regions[2]);
    };
    assert_eq!(plot.curves[0].formula, "f(r) for r in 0 s..2 s");
    assert!(
        !worksheet.report().contains("error"),
        "{}",
        worksheet.report()
    );
}

#[test]
fn regions_are_placed_on_the_grid_apart_and_in_order() {
    let formula = |name: &str| define(&id(name), &real("1"));
    let regions = [
        math(0, &formula("a")),
        region(40, 0, &format!("<math>{}</math>", formula("b"))),
        math(20, &formula("c")),
        math(1100, &formula("d")),
    ];
    let mut import = import(&file(&regions.concat(), &[]));
    let measured = [Measured {
        width: 120.0,
        height: 50.0,
        baseline: 30.0,
    }; 4];
    mcdx::place(&mut import.worksheet, &measured);
    let places: Vec<(f32, f32)> = import
        .worksheet
        .regions
        .iter()
        .map(|r| (r.x, r.y))
        .collect();
    let [a, b, c, d] = places[..] else {
        panic!("{places:?}");
    };
    // One height stays one row, the two apart.
    assert_eq!(a.1, b.1);
    assert!(b.0 >= a.0 + 120.0, "{places:?}");
    // The one below doesn't reach into it, and the last is whole on the second page.
    assert!(c.1 - 30.0 >= a.1 + 20.0, "{places:?}");
    assert!(
        d.1 - 30.0 >= import.worksheet.page_size.length(),
        "{places:?}"
    );
    assert!(places.iter().all(|p| p.0 % 8.0 == 0.0 && p.1 % 8.0 == 0.0));
    let order: Vec<usize> = import.worksheet.order();
    assert_eq!(order, [0, 1, 2, 3]);
}

#[test]
fn a_bitmap_is_converted_and_other_files_are_refused() {
    let relations =
        r#"<Relationships><Relationship Id="R1" Target="/mathcad/media/a.png"/></Relationships>"#;
    let picture = region(
        0,
        0,
        r#"<picture><png item-idref="R1" display-width="100" display-height="50"/></picture>"#,
    );
    let data = file(
        &picture,
        &[
            ("mathcad/_rels/worksheet.xml.rels", relations.as_bytes()),
            ("mathcad/media/a.png", b"BM a bitmap"),
        ],
    );
    let png = b"\x89PNG\r\n\x1a\n".to_vec();
    let converted = mcdx::read(&data, &|_| Some(png.clone())).expect("imported");
    let Content::Picture(picture) = &converted.worksheet.regions[0].content else {
        panic!("{:?}", converted.worksheet.regions);
    };
    assert_eq!((picture.format, picture.width), (Format::Png, 100.0));
    assert!(import(&data).summary().is_some());
    assert!(mcdx::read(b"# mathgui 1\n", &|_| None).is_err());
    assert!(mcdx::read(&zipped(&[("other", b"")]), &|_| None).is_err());
}

fn range(from: &str, to: &str) -> String {
    format!("<ml:range>{}{}</ml:range>", real(from), real(to))
}

#[test]
fn indexes_stay_where_the_file_counts_from_one() {
    let element = |of: &str, at: String| apply("indexer", &[id(of), at]);
    let vector = format!(
        r#"<ml:matrix rows="2" cols="1">{}{}</ml:matrix>"#,
        real("5"),
        real("6")
    );
    let formulas = [
        define(&id("d"), &vector),
        define(&id("k"), &range("1", "2")),
        define(&element("t", id("k")), &element("d", id("k"))),
        define(
            &id("b"),
            &shown(&element("t", real("1")), "<ml:placeholder/>"),
        ),
    ];
    let regions: String = (0..).zip(&formulas).map(|(i, f)| math(40 * i, f)).collect();
    let settings = r#"<calculation><builtInVariables array-origin="1"/></calculation>"#;
    let data = file(
        &regions,
        &[("mathcad/settings/calculation.xml", settings.as_bytes())],
    );
    let out = import(&data).worksheet.report();
    assert!(out.contains("t := [d[k] for k in 1..2]\n"), "{out}");
    assert!(out.ends_with("b := t[1] = 5\n"), "{out}");
}

#[test]
fn a_formula_that_fails_leaves_the_ones_after_it_alone() {
    let element = |of: &str| apply("indexer", &[id(of), id("k")]);
    let square = apply("mult", &[id("k"), id("k")]);
    let out = report(&[
        define(&id("k"), &range("0", "2")),
        define(&element("t"), &apply("integral", &[])),
        define(&id("s"), &square),
    ]);
    assert!(out.ends_with("s := k .* k\n"), "{out}");
}

#[test]
fn a_text_that_cannot_be_read_does_not_stop_the_import() {
    let regions =
        region(0, 0, r#"<text item-idref="R1"/>"#) + &math(40, &define(&id("a"), &real("1")));
    let import = import(&file(&regions, &[]));
    let contents: Vec<_> = import
        .worksheet
        .regions
        .iter()
        .map(|r| &r.content)
        .collect();
    assert_eq!(
        contents,
        [
            &Content::Text("**Not imported:** a text MathGUI can't read".into()),
            &Content::Math("a := 1".into())
        ]
    );
    assert!(import.summary().is_some());
}

#[test]
fn a_curves_variable_is_no_other_name_in_it() {
    let subscripted = r#"<ml:id labels="VARIABLE"><Span>t<Subscript>1</Subscript></Span></ml:id>"#;
    let plot = |y: String| {
        let axis = |name: &str, formula: &str| {
            format!(
                "<{name}><plotEquations><plotEquation><math>{formula}</math></plotEquation></plotEquations></{name}>"
            )
        };
        let axes = axis("xAxis", subscripted) + &axis("yAxis", &y);
        region(0, 80, &format!("<plot><axes>{axes}</axes></plot>"))
    };
    let curve = |y: String| {
        let regions = math(0, &define(&id("t"), &real("3")))
            + &math(40, &define(subscripted, &range("0", "2")))
            + &plot(y);
        match &import(&file(&regions, &[])).worksheet.regions[2].content {
            Content::Plot(plot) => plot.curves[0].formula.clone(),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(
        curve(apply("mult", &[real("2"), subscripted.into()])),
        "2*t for t in 0..2"
    );
    assert_eq!(
        curve(apply("mult", &[id("t"), subscripted.into()])),
        "t*t_1 for t_1 in 0..2"
    );
}

#[test]
fn regions_beside_the_page_go_below_their_row() {
    let formula = |name: &str| format!("<math>{}</math>", define(&id(name), &real("1")));
    let regions = [
        region(0, 0, &formula("a")),
        // Begins on the page, but reaches over its edge.
        region(650, 0, &formula("b")),
        region(900, 0, &formula("c")),
        region(3000, 0, &formula("d")),
        region(9000, 0, &formula("e")),
        region(0, 60, &formula("f")),
    ];
    let mut import = import(&file(&regions.concat(), &[]));
    let summary = import.summary().expect("told");
    assert!(summary.contains("beside the page: moved onto it (3 times)"));
    let size = Measured {
        width: 300.0,
        height: 40.0,
        baseline: 20.0,
    };
    mcdx::place(&mut import.worksheet, &[size; 6]);
    let regions = &import.worksheet.regions;
    let (start, end) = import.worksheet.between_margins();
    assert!(
        regions.iter().all(|r| r.x >= start && r.x + 300.0 <= end),
        "{regions:?}"
    );
    let y: Vec<f32> = regions.iter().map(|r| r.y).collect();
    // The page has room for two of them beside one another.
    assert_eq!((y[0], y[2]), (y[1], y[3]));
    for (above, below) in [(1, 2), (3, 4), (4, 5)] {
        assert!(y[below] >= y[above] + 40.0, "{y:?}");
    }
    assert_eq!(import.worksheet.order(), [0, 1, 2, 3, 4, 5]);
}

/// What a sum, an integral or a derivative goes over: `variable`, and `of`.
fn lambda(variable: &str, of: &str) -> String {
    format!(
        "<ml:lambda><ml:boundVars>{}</ml:boundVars>{of}</ml:lambda>",
        id(variable)
    )
}

#[test]
fn integrals_derivatives_and_roots_are_translated() {
    let square = || apply("pow", &[id("t"), real("2")]);
    let bound = |which: &str, of: &str| format!("<ml:{which}Bound>{of}</ml:{which}Bound>");
    let integral = apply(
        "integral",
        &[
            lambda("t", &square()),
            bound("lower", &real("0")),
            bound("upper", &id("t")),
        ],
    );
    let function = format!(
        "<ml:function>{}<ml:boundVars>{}</ml:boundVars></ml:function>",
        id("F"),
        id("t")
    );
    let second = |degree: &str| apply("derivative", &[lambda("t", &square()), degree.to_owned()]);
    let root = call(
        r#"<ml:id labels="FUNCTION">root</ml:id>"#,
        &[
            apply("minus", &[square(), real("2")]),
            id("t"),
            real("0"),
            real("2"),
        ],
    );
    let out = report(&[
        define(&function, &integral),
        define(&id("t"), &real("3")),
        define(&id("a"), &apply("derivative", &[lambda("t", &square())])),
        define(
            &id("b"),
            &second("<ml:degree><ml:real>2</ml:real></ml:degree>"),
        ),
        define(&id("c"), &second("<ml:placeholder/>")),
        define(&id("d"), &root),
    ]);
    assert_eq!(
        out,
        "F(t) := integral(t^2 for t in 0..t)\n\
         t := 3\n\
         a := derivative(t^2, t)\n\
         b := derivative(t^2, t, 2)\n\
         c := derivative(t^2, t)\n\
         d := root(t^2 - 2 for t in 0..2)\n"
    );
}

#[test]
fn functions_of_data_get_their_names_here() {
    let function = |name: &str| format!(r#"<ml:id labels="FUNCTION">{name}</ml:id>"#);
    let vector = |a: &str, b: &str| {
        let elements = [real(a), real(b)].concat();
        format!(r#"<ml:matrix rows="2" cols="1">{elements}</ml:matrix>"#)
    };
    let of = |name: &str, args: &[String]| call(&function(name), args);
    let table = [vector("0", "10"), vector("4", "8"), real("5")];
    let out = report(&[
        define(&id("a"), &of("linterp", &table)),
        define(&id("b"), &of("length", &[vector("1", "2")])),
        define(&id("c"), &of("Stdev", &[vector("1", "3")])),
        define(&id("d"), &of("mean", &[vector("1", "2")])),
    ]);
    assert_eq!(
        out,
        "a := interp(5, [0; 10], [4; 8])\nb := count([1; 2])\nc := stdev([1; 3])\nd := mean([1; 2])\n"
    );
    // That of a whole population isn't a sample's.
    let import = import(&file(
        &math(0, &define(&id("a"), &of("stdev", &table[..1]))),
        &[],
    ));
    assert!(import.worksheet.report().is_empty());
}
