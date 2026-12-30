# MathGUI

MathGUI is a worksheet calculator for engineering and science. Formulas, text, plots, and pictures can be placed anywhere on a page, and all results are updated automatically whenever something changes. It runs on Linux, macOS, and Windows.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="mathgui-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="mathgui-light.png">
  <img alt="A worksheet in MathGUI with text, formulas, and two plots: measured data points with a fitted line, and the gain of a low-pass filter" src="mathgui-light.png">
</picture>

For example, these three formulas calculate the braking distance of a car:

```
v := 50 km/h
a := 7.5 m/s^2
v^2/(2*a) = m
```

The `= m` at the end of the last formula asks for the result in meters. On the page, all formulas are typeset as in a textbook, so the division becomes a fraction and the exponent is raised. Formulas can also be entered graphically, by filling in fractions, exponents, and roots directly.

When MathGUI starts for the first time, it opens an interactive tour that introduces the most important features. The tour is also available from the menu (*Help → Interactive Tour*), and *Help → Feature Guide* describes all features in detail.

## Features

### Calculations

MathGUI works with real and complex numbers, vectors, and matrices. Worksheets can define their own variables and functions, including piecewise functions, and there are built-in functions for everything from trigonometry to basic statistics. MathGUI also calculates sums, products, integrals, derivatives, and roots of equations numerically.

Numbers can have units, and MathGUI checks that they fit together. Adding meters to seconds is an error, for example. Each result can be displayed in any suitable unit. Besides SI units, MathGUI supports many others, such as inches, pounds, kilowatt-hours, and bytes. *Help → Constants, Functions, and Units* lists everything that is available.

### Plots

Plots can show functions and data points, with units and logarithmic scales on the axes. They can also contain arrows, which is useful for forces and for complex numbers such as impedances.

### Worksheets

Text is written in Markdown and can contain formulas. Pages are in A4 or Letter format and can have headers, footers, and page numbers. Worksheets can be exported as PDF, and individual formulas and plots can be saved as SVG for use in other documents.

Worksheets are saved as plain text files with the extension `.mgw`, which also works well with version control. After a crash, MathGUI offers to restore unsaved changes the next time it starts. MathCAD `.mcdx` files can be imported as well, and MathGUI reports anything it had to leave out.

## Installation

### Linux

On Arch Linux and its derivatives, MathGUI is available in the AUR. The package [`mathgui-bin`](https://aur.archlinux.org/packages/mathgui-bin) installs the prebuilt version, and [`mathgui`](https://aur.archlinux.org/packages/mathgui) builds it from source.

On all other distributions, download the archive for x86_64 or arm64 from the [latest release](https://github.com/cbrnr/mathgui/releases/latest), extract it, and run `./install.sh` in the extracted folder. This installs MathGUI for the current user and doesn't need root access. To remove it again, run `./install.sh --uninstall`. MathGUI requires glibc 2.35 or later.

### macOS

Download the disk image from the [latest release](https://github.com/cbrnr/mathgui/releases/latest), open it, and drag MathGUI to the Applications folder. MathGUI requires a Mac with Apple silicon and macOS 11 or later.

### Windows

Download the installer from the [latest release](https://github.com/cbrnr/mathgui/releases/latest) and run it. It doesn't need administrator rights. Because the installer is not signed yet, Windows may show a SmartScreen warning. In this case, click *More info* and then *Run anyway*. MathGUI requires a 64-bit version of Windows 10 or 11.

### Updates

MathGUI checks GitHub for a new version when it starts, but at most once a day. This can be turned off in the settings.

## Building from source

Building MathGUI requires a recent version of stable [Rust](https://rustup.rs) (at least 1.95). This command builds and starts MathGUI:

```
cargo run -p mathgui --release
```

MathGUI can also print the results of a worksheet in the terminal:

```
cargo run -p mathgui -- eval examples/guide.mgw
```

More information on working with the source code is available in [CONTRIBUTING.md](CONTRIBUTING.md).

## License

MathGUI is available under the [BSD 3-Clause License](LICENSE). It includes the STIX Two fonts, which are available under the [SIL Open Font License](crates/mathgui-layout/assets/STIXTwo-OFL.txt).
