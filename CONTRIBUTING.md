# Contributing to MathGUI

Bug reports, ideas, and pull requests are welcome. For larger changes, please open an [issue](https://github.com/cbrnr/mathgui/issues) first, so that the approach can be discussed before any work goes into it.

## Setting up

MathGUI is written in stable Rust (version 1.95 or later), which is best installed with [rustup](https://rustup.rs). A C compiler is also required, because some dependencies contain C code.

- **Linux:** Install a C compiler with the package manager, for example `sudo pacman -S base-devel` on Arch or `sudo apt install build-essential` on Debian and Ubuntu.
- **macOS:** Install the Xcode Command Line Tools with `xcode-select --install`.
- **Windows:** Install the [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the "Desktop development with C++" workload.

The following command builds and starts MathGUI:

```
cargo run -p mathgui --release
```

Debug builds don't contain debug information, which makes them faster and smaller. To use a debugger, build with `CARGO_PROFILE_DEV_DEBUG=true`.

## Before opening a pull request

CI runs these commands on Linux, macOS, and Windows, and all of them must succeed:

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

New features and bug fixes should come with tests. Tests check what MathGUI does (results, positions on the page, what a window shows) rather than how it does it internally. The window is tested without a screen or a graphics card, so these tests run everywhere.

Some tests compare the results of whole worksheets with the files in `crates/mathgui-core/tests/golden`. If a change affects them on purpose, this command updates the files, and the differences should be reviewed before committing them:

```
MATHGUI_BLESS=1 cargo test -p mathgui-core --test all golden
```

Changes that users will notice also need a line in `CHANGELOG.md` under `[UNRELEASED]`. It should be a single sentence that starts with a verb, such as "Add bytes and bits as units".

## Architecture

The workspace consists of three crates:

- `mathgui-core` contains everything that doesn't need a window: the language with its parser and evaluator, units, worksheets and their file format, and the logic for editing formulas.
- `mathgui-layout` arranges formulas, text, and plots on the page, similar to how TeX does it. It returns the positions of all characters and lines, but doesn't draw anything.
- `mathgui` is the application. It draws the page with [egui](https://github.com/emilk/egui) and contains the menus, windows, and exports.

A formula is always stored as text. The parser turns this text into a syntax tree, and the evaluator calculates the result. In graphical mode, a formula is edited as a tree of fractions, exponents, and other structures, which is written as text again before it is parsed. This means that both modes share the same parser and always give the same results.

Results are calculated on a separate thread, so the window never has to wait for them. After a change, only the formulas that depend on it are calculated again.

`AGENTS.md` describes the design and the conventions in more detail. It is written for AI coding agents, but it is also a useful reference for everyone else.

## Screenshots and icons

The screenshots in the README show an example from the interactive tour. The tests can create them again after the interface has changed (this requires a graphics card):

```
MATHGUI_SCREENSHOTS=/tmp cargo test -p mathgui --test all screenshots_for_the_readme
cp /tmp/readme-light.png mathgui-light.png
cp /tmp/readme-dark.png mathgui-dark.png
```

All icons are created from `crates/mathgui/assets/mathgui.svg` with `python3 scripts/icons.py`, which requires `rsvg-convert`.

## Releasing

Pushing a tag to GitHub starts a workflow that prepares the release:

1. Set the new version in `Cargo.toml` and run `cargo build` to update `Cargo.lock`.
2. In `CHANGELOG.md`, replace `[UNRELEASED]` with the version in brackets, for example `[0.2.0]`, and set the current date.
3. Commit these changes to `main`, and then create and push the tag:

   ```
   git tag v0.2.0
   git push origin v0.2.0
   ```

4. The workflow checks that the tag matches the version and the changelog, runs all tests, builds the packages, and creates a draft release. Review this draft on the [releases page](https://github.com/cbrnr/mathgui/releases) and publish it.
5. Update the AUR packages [`mathgui`](https://aur.archlinux.org/packages/mathgui) and [`mathgui-bin`](https://aur.archlinux.org/packages/mathgui-bin). [aur-pkgbuild-updater](https://github.com/cbrnr/aur-pkgbuild-updater) opens a pull request for each of them within a few hours.

A version with a hyphen, such as `0.2.0-rc.1`, becomes a pre-release, which the update check in MathGUI ignores.
