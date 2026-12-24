# MathGUI

MathGUI is a cross-platform worksheet calculator in Rust for everyday engineering and science calculations: math, text and plot regions on a page, formulas entered as text or graphically (dual mode).

**Read `PLAN.md` first: scope, architecture, linear syntax and milestones.** M0 (skeleton and spike), M1 (core language), M2 (worksheet in text mode), M3 (typeset display), M4 (structural editor), M5 (picture regions) and M6 (units) are done; M7 (vectors, matrices, ranges) is next.

## Layout

```
crates/mathgui-core    no GUI: AST, parser, printer, units, values, evaluator, built-ins, worksheet (math, text and picture regions) and file format, undo history; the formula editing tree (rows) and caret; the structural editor; statements typeset as rows; the Markdown subset
crates/mathgui-layout  no GUI: TeX-style layout of the editing tree with the math font's MATH table, and of text regions; embeds STIX Two Math and Text
crates/mathgui         eframe/egui app; everything lives in its lib, `main.rs` only dispatches the parsed command
PLAN.md                plan and decisions
```

## Design

- The language: `parse` reads text mode's syntax into `ast::Statement`s, `Display` prints them back canonically (parsing the printed text gives the same tree, checked with proptest), `eval::Scope` runs them in worksheet order. Values are `num_complex::Complex64`, exactly real where everything that made them was.
- `mathgui eval FILE` prints a worksheet's report (`Worksheet::report`); the golden files in `crates/mathgui-core/tests/golden` pin it.
- Backslash commands (`mathgui_core::commands`) name characters only, Greek letters and the angle sign: `\alpha` is α, `\angle` is ∠, in the parser and the editor alike; a root is `sqrt`, never `\sqrt`. Predefined names (`builtins::reserved`: `π`, `e`, the functions) can't be defined; `pi` is a plain name. The imaginary unit follows a number (`4i`, `1j`: `Expr::Imaginary`); `i` and `j` alone are names. Settings choose the letter formulas and results show (`typeset::ImaginaryUnit`, passed through `typeset` and `layout_text`); the printer and `eval`'s report write `i`.
- `5∠30°` (`Op::Polar`) is a complex number by magnitude and angle, in radians without a unit; `@` types `∠`. It binds tighter than `*`, `/` and unary minus, less than `^`. After the angle only an angle's unit is its own; another is the whole number's (`230∠30° V` is `(230∠30°) V`; `units::unit_roles` tells the two apart on rows, as the parser does). `Z = ∠` and `Z = ∠ kΩ` show a value in polar form (`ast::Form`).
- Units (`mathgui_core::units`) follow a number or parentheses and nothing else (`5 m`, `9.81 m/s^2`, `(3 + 4i) Ω`: `Expr::Quantity`); there is no implicit multiplication, so a name after a number is a unit or an error. Their names are no names of the language, so `m` stays free for a variable. A `Value` is a complex number in SI with a `Dim` (whole powers of the base units). `x = km/h` shows a value in a unit (`Statement::form`), and so does a definition ending in `=` (`v := 36 km/h = m/s`, `Statement::Define`'s `shown`); `Outcome::shown` formats it, and its number is drawn between `=` and the unit, a polar form's magnitude and angle around its `∠` (`mathgui_layout::layout_with_insets`, `Formula::insets`).. A formula being edited shows no result, only what was typed (and an error). The layout sets units upright by `units::unit_nodes`, which mirrors the parser's rule on rows. It reports their items (`Formula::units`), drawn muted where Settings say so (`Settings::muted_units`, `Inks`); text mode colors the same units through its layouter (`parts::unit_chars`).
- Formulas are edited as a tree of rows (`mathgui_core::rows`): characters, fractions, superscripts, subscripts, roots, parentheses; an empty row is a placeholder. `Row::linear` writes a tree as text mode's syntax (an empty row as `■`, which the parser refuses), so the parser reads graphical mode's formulas too. The file format stores linear text.
- The structural editor (`mathgui_core::editor::Editor`) holds a tree, its caret and a selection in one row, and turns keys into edits (`/` a fraction of the operand before the caret, `^`, `_`, `√`, `(`, `\alpha` α, Space widens the selection, Backspace takes structures apart); its rules are in its module doc and PLAN.md's "Structural editor decisions". Tests type key sequences and compare the trees.
- Space selects a level more at each press, by the operators' precedence (`mathgui_core::parts`: operand, product, sum, list, equation, definition, then the structure around the row), in graphical mode and text mode alike: `parts::widen_text` reads text mode's text as a tree, mapped back to its characters. A drag selects in the row around both ends (`parts::between`, `Editor::select_to`); a double-click the operand under the pointer (`parts::operand_at`, `Editor::select_operand`), a triple-click all. UI tests of double-clicks need `window_stepping` at 60 fps: kittest's default quarter second a frame nearly fills egui's double-click delay. In text mode Space is never typed, and text that parses is spaced as printed where only spaces change (`print::tidy`).
- `mathgui_core::typeset` turns statements and results into rows: `/` a fraction, `^` a superscript, `sqrt` a radical, `x_1` a subscript, `1.5e9` 1.5×10⁹, parentheses only where the tree needs them (a proptest reads typeset rows back to the same AST).
- Layout is GUI-free: `mathgui_layout::layout` returns glyphs, rules, placeholders, paths and caret stops in points (y down, baseline at 0); `layout_text` lays out a text region's Markdown (`mathgui_core::markdown`) in lines, inline math through `layout`. Each glyph names its face; the app only draws them (`ui/sheet.rs`), each face an egui font family (`ui/fonts.rs`).
- Fractions keep numerator and denominator at full size; scripts shrink by the font's script scale. A name of one letter is drawn in math italic, longer ones upright.
- A region is drawn typeset until it gets the keyboard, then as its text in a `TextEdit`; a click on it edits it (a click on a link opens it). Return makes room below a region as it is typeset or edited, whichever reaches further.
- The UI thread never waits for a computation: `calc::Calculator` evaluates a copy of the worksheet on a worker thread after each change; only the newest copy waiting is evaluated, and results whose region's text changed since aren't shown.
- The worksheet view (`ui/sheet.rs`) edits a formula in graphical mode with the `Editor`, drawn through the layout with its caret (`Formula::stop`, `row_box`, `vertical` for Up and Down), and a formula in text mode or a text region as an egui `TextEdit`. ⌘E (`Action::ToggleTextMode`, a key without a menu item) switches the formula edited; the toolbar's two joined segments (`Tool::segment`) and the Edit menu's two checked items choose its mode (`Action::EditGraphically`, `EditAsText`), disabled while no formula is edited; Settings give the mode new ones start in. View → Show Grid (`Settings::grid`) draws the grid regions snap to. A region's `x,y` is where its (first) baseline begins (`Typeset::baseline`, and the text field's own when edited), a picture's its left top corner; a drag snaps live (`Dragging`). The toolbar shows the zoom, a menu of `ZOOMS` (`Action::Zoom`). The region keeps the text (`formula_text`); trees of formulas that don't parse are kept in the session by region id and text. Regions have ids that undo snapshots keep, so the keyboard stays in a region whose index changes. Undo is `mathgui_core::history::History` over snapshots; the typing in one region is one step. While a region's text has the keyboard, only keys with ⌘ (Ctrl) reach the app, and the text field never sees them (it would undo on its own).
- Regions are selected in `ui/sheet/selection.rs` (`Sheet::selected`): a click on the edge (anywhere on a picture), Shift+click, a drag on the page (`Marquee`), Esc from editing, ⌘A, Tab, Shift+arrows from the insertion point; a click inside edits. A drag or the arrow keys move all those selected. `mathgui_core::arrange` aligns and distributes them (`Action::Arrange`; the Arrange menu and a right click's, `menu::region_menu`). `ui/sheet/clipboard.rs` copies them as a worksheet file's text.
- Regions are always on the grid: whatever moves them snaps, so right edges, centers and gaps are aligned to half a step of it. Aligning again must move nothing (checked with proptest). Regions are evaluated by their baselines' places, so arranging them can change results.
- The palette (`ui/palette.rs`), a panel at the right, puts structures and symbols into what has the keyboard (`Sheet::palette_target`): keys into a formula edited graphically, text mode's syntax into one edited as text, only symbols into a text region; at the insertion point it starts a formula. Buttons that can't act are disabled. Its buttons aren't focusable. A press outside the worksheet (the toolbar, the palette, a menu) leaves the keyboard with the text field that has it, so their buttons act on it.
- Never call `Context::read_response` for the focused widget after the regions are shown: it runs egui's interaction again, which takes the focus from a field the pointer was released away from. Read `this_pass.widgets` instead (as `ui/focus.rs` does).
- A picture region (`Content::Picture`) keeps its file's bytes unchanged in an `Arc<[u8]>` (undo snapshots and the calculator's copies share them), its size on the page and its format; the file holds them in Base64. `ui/picture.rs` reads a file's natural size (a PNG's or JPEG's resolution, an SVG's width and height) and keeps a texture per region: PNG and JPEG decoded once, SVG drawn with resvg again at each size shown. Pictures come from Insert → Picture…, `Event::PasteImage` (kept as PNG) and files dropped (`raw.dropped_files`); its corner scales it.
- The tour (`examples/demo.mgw`, embedded by `document::tour`) opens from Help → Interactive Tour as an unsaved worksheet without a file (`Pending::Tour`), and on the first start without a file (`App::open_first`; eframe's storage keeps that it was shown).
- File → Recent Files (`menu::Item::RecentFiles`) lists the files last opened or saved (`recent::RecentFiles`, kept in eframe's storage); `MenuState::recent` names them, and the native menu refills its submenu when they change.
- File dialogs go through `document::FileDialogs`, so tests answer them (`open`, `save`, `picture`).

## Conventions

- Stable Rust, edition 2024. `cargo fmt` and `cargo clippy --workspace --all-targets -- -D warnings` must be clean.
- Error handling: `thiserror` in library crates, `anyhow` only in the app. No `unwrap()` outside tests.
- `unsafe` only where unavoidable (native menus on Windows, AppKit on macOS, the console on Windows), with a `// SAFETY:` comment.
- Tests are behavioral: they check outputs (carets visited, glyph positions, what the window does), not internal structure. Use `proptest` for properties over random trees.
- Integration tests live in one binary per crate, `tests/all/`, a module per area (`main.rs` lists them).
- Doc comments say what something is or does, in plain sentences.
- No AI attribution anywhere: no `Co-Authored-By` trailers or "Generated with" lines in commits, pull requests, issues, release notes or files.

## Commands

```
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo run -p mathgui --release
MATHGUI_BLESS=1 cargo test -p mathgui-core --test all golden          # rewrite the golden .out files; review the diff
cargo run -p mathgui -- eval FILE.mgw
MATHGUI_SCREENSHOTS=DIR cargo test -p mathgui --test all screenshots   # light and dark screenshots of the window into DIR
```
