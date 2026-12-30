# MathGUI

MathGUI is a worksheet calculator for engineering and science. You place formulas, text, plots, and pictures anywhere on a page, and MathGUI calculates the results and updates them whenever you change something. It runs on macOS, Windows, and Linux.

For example, these three formulas calculate the braking distance of a car:

```
v := 50 km/h
a := 7.5 m/s^2
v^2/(2*a) = m
```

The `= m` at the end of the last formula asks for the result in meters, which is 12.8601 m. On the page, all formulas are typeset as in a textbook, so the division becomes a fraction and the exponent is raised. If you prefer, you can also build formulas graphically and fill in fractions, exponents, and roots directly.

When you start MathGUI for the first time, it opens an interactive tour that introduces the most important features. You can open it again at any time with Help → Interactive Tour.

> MathGUI is still in early development.

## Features

### Calculations

MathGUI works with real and complex numbers, vectors, and matrices. You can define your own variables and functions, including piecewise functions, and use the built-in ones for everything from trigonometry to basic statistics. It also calculates sums, products, integrals, derivatives, and roots of equations numerically.

Numbers can have units, and MathGUI checks that they fit together. Adding meters to seconds is an error, for example, and you can display each result in the unit you want. Besides SI units, it supports many others, such as inches, pounds, kilowatt-hours, and bytes. Help → Constants, Functions, and Units lists everything that is available.

### Plots

You can plot functions and data points, with units and logarithmic scales on the axes. Plots can also show arrows, which is useful for forces and for complex numbers such as impedances.

### Worksheets

Text is written in Markdown and can contain formulas. Pages are in A4 or Letter format and can have headers, footers, and page numbers. You can export a worksheet as PDF, or save individual formulas and plots as SVG to use them in other documents.

Worksheets are saved as plain text files with the extension `.mgw`, which also works well with version control. If MathGUI or your computer crashes, it offers to restore your unsaved changes the next time you start it. MathGUI can also import MathCAD `.mcdx` files, although it leaves out anything it doesn't support and tells you about it.

## Installation

You can download MathGUI from the [latest release](https://github.com/cbrnr/mathgui/releases/latest). All packages also associate worksheet files with MathGUI, so you can open them with a double-click.

### macOS

MathGUI requires a Mac with Apple silicon and macOS 11 or later. Open `MathGUI-<version>-macos-arm64.dmg` and drag MathGUI to the Applications folder.

### Windows

MathGUI requires a 64-bit version of Windows 10 or 11. Run the installer `MathGUI-<version>-windows-x86_64.exe`, which doesn't need administrator rights. Because the installer is not signed yet, Windows may show a SmartScreen warning. In this case, click "More info" and then "Run anyway".

### Linux

MathGUI requires glibc 2.35 or later and is available for x86_64 and arm64. Extract `mathgui-<version>-linux-<architecture>.tar.gz` and run `./install.sh` in the extracted folder. This installs MathGUI for your user account and doesn't need root access. To remove it again, run `./install.sh --uninstall`.

### Updates

MathGUI checks GitHub for a new version when it starts, but at most once a day. You can turn this off in the settings.

## Building from source

You need a recent version of stable [Rust](https://rustup.rs) (at least 1.95). This command builds and starts MathGUI:

```
cargo run -p mathgui --release
```

MathGUI can also print the results of a worksheet in the terminal:

```
cargo run -p mathgui -- eval examples/demo.mgw
```

Use `cargo test --workspace` to run the tests.

## License

MathGUI is available under the [BSD 3-Clause License](LICENSE). It includes the STIX Two fonts, which are available under the [SIL Open Font License](crates/mathgui-layout/assets/STIXTwo-OFL.txt).
