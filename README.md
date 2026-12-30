# MathGUI

A cross-platform worksheet calculator for everyday engineering and science calculations. Math, text, plots, and pictures sit freely on a page; formulas are evaluated top to bottom and shown typeset. Enter a formula as text (`v_0 := sqrt(2*9.81 m/s^2*h)`) or graphically, with fractions, scripts, and roots built as you type, and switch between the two at any time.

- Real and complex numbers, also by magnitude and angle (`5∠30°`), built-in functions, and factorials (`n!`)
- Piecewise definitions (`f(x) := {0 if x < 0; x^2 otherwise}`)
- Vectors and matrices (`[1, 2; 3, 4]*[5; 6]`), with determinants, inverses, operators and functions applied to each element (`v .+ 1`, `sin.(v)`), and vectors joined (`[v; w]`)
- Means and standard deviations of data, and tables read between their points (`interp(x, X, Y)`)
- Ranges (`0..10 step 0.1`) and vectors made element by element (`[t^2 for t in 0..10]`), and rows and columns of a matrix (`A[1, ..]`)
- Sums and products, `sum(k^2 for k in 1..n)` and `product(…)`, typeset with Σ and Π
- Integrals (`integral(v(t) for t in 0..10 s)`), derivatives (`derivative(s(t), t)`), and roots (`root(cos(x) - x for x in 0..1)`), all numeric and with units
- Results that follow each change at once, as only what depends on it is calculated again
- Units with dimension checks, percent and bytes (`kB` and `KiB`) among them, and a unit of your choice for each result (`v_0 = km/h`)
- Plots of functions, vectors, and points, with units and logarithmic axes, and of arrows for complex numbers and forces (`0 -> Z_R -> Z`)
- Text regions in a subset of Markdown, with inline math
- Regions placed freely on a grid, and selected, aligned, distributed, and copied together
- Space inserted and removed anywhere on the page with Return and Backspace, as in a word processor
- PNG, JPEG, and SVG pictures, kept in the worksheet file
- A4 or Letter pages with page breaks, headers, footers, and page numbers, exported as PDF
- Export of single regions or a page as SVG, to use in other documents
- Unsaved changes restored after a crash or a power cut
- A check for a newer version on GitHub at startup, at most once a day, which Settings can turn off
- Import of MathCAD `.mcdx` files, as far as MathGUI supports what they hold

The first start opens a tour of what MathGUI can do; Help → Interactive Tour brings it back.

MathGUI is in early development.

## Installation

Download MathGUI from the [latest release](https://github.com/cbrnr/mathgui/releases/latest):

- **macOS** (Apple silicon, macOS 11 or later): open `MathGUI-<version>-macos-arm64.dmg` and drag MathGUI to Applications. The app is signed and notarized.
- **Windows** (64-bit Windows 10 or 11): run `MathGUI-<version>-windows-x86_64.exe`. It installs MathGUI for the current user, without administrator rights, unless you choose otherwise. The installer isn't signed yet, so SmartScreen may warn about it: click More info, then Run anyway.
- **Linux** (x86_64 or arm64, glibc 2.35 or later): extract `mathgui-<version>-linux-<x86_64|arm64>.tar.gz` and run `./install.sh` in it. It installs MathGUI for the current user, without root; `./install.sh --uninstall` removes it again.

Each makes MathGUI the app that worksheets (`.mgw`) belong to.

## Building

MathGUI needs a recent stable Rust (see `rust-version` in `Cargo.toml`).

```
cargo run -p mathgui --release                     # open the app
cargo run -p mathgui -- eval examples/demo.mgw     # print a worksheet's results
cargo test --workspace
```

## License

MathGUI is licensed under the [BSD 3-Clause License](LICENSE). It includes the STIX Two fonts, licensed under the [SIL Open Font License](crates/mathgui-layout/assets/STIXTwo-OFL.txt).
