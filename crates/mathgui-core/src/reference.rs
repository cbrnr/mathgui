//! What the language has built in, described for people to look up: the predefined constants
//! and functions, the units and their prefixes, and physical constants, which aren't
//! predefined but come with a definition to put into a worksheet.
//!
//! The descriptions are kept complete by tests against the language's own tables
//! ([`crate::builtins`], [`crate::units`]).

/// A predefined constant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Constant {
    pub name: &'static str,
    /// Its value as shown, rounded.
    pub value: &'static str,
    pub about: &'static str,
}

/// The predefined constants, whose names can't be defined.
pub const CONSTANTS: &[Constant] = &[
    Constant {
        name: "π",
        value: "3.14159…",
        about: "Circle Constant",
    },
    Constant {
        name: "e",
        value: "2.71828…",
        about: "Euler's Number",
    },
];

/// A physical constant: a name usual for it, which stays free for other uses until it is
/// defined, and its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Physical {
    pub name: &'static str,
    /// Its value in text mode's syntax.
    pub value: &'static str,
    pub about: &'static str,
}

impl Physical {
    /// The formula that defines it.
    pub fn definition(&self) -> String {
        format!("{} := {}", self.name, self.value)
    }
}

const fn physical(name: &'static str, value: &'static str, about: &'static str) -> Physical {
    Physical { name, value, about }
}

/// Physical constants: exact values of the SI, and else those of CODATA 2022.
pub const PHYSICAL: &[Physical] = &[
    physical("g", "9.80665 m/s^2", "Standard Gravity"),
    physical("c", "299792458 m/s", "Speed of Light"),
    physical("G", "6.6743e-11 m^3/(kg*s^2)", "Gravitational Constant"),
    physical("h", "6.62607015e-34 J*s", "Planck Constant"),
    physical("q_e", "1.602176634e-19 C", "Elementary Charge"),
    physical("ε_0", "8.8541878188e-12 F/m", "Vacuum Permittivity"),
    physical("μ_0", "1.25663706127*10^-6 N/A^2", "Vacuum Permeability"),
    physical("k_B", "1.380649e-23 J/K", "Boltzmann Constant"),
    physical("N_A", "6.02214076e23 mol^-1", "Avogadro Constant"),
    physical("R", "8.31446261815324 J/(mol*K)", "Molar Gas Constant"),
    physical("F", "96485.33212331001 C/mol", "Faraday Constant"),
    physical(
        "σ",
        "5.670374419e-8 W/(m^2*K^4)",
        "Stefan–Boltzmann Constant",
    ),
    physical("m_e", "9.1093837139e-31 kg", "Electron Mass"),
    physical("m_p", "1.67262192595e-27 kg", "Proton Mass"),
    physical("m_u", "1.66053906892e-27 kg", "Atomic Mass Constant"),
];

/// A predefined function, or one of its uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Function {
    pub name: &'static str,
    /// A call of it.
    pub usage: &'static str,
    pub about: &'static str,
}

/// Functions that belong together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Functions {
    pub title: &'static str,
    pub functions: &'static [Function],
}

const fn f(name: &'static str, usage: &'static str, about: &'static str) -> Function {
    Function { name, usage, about }
}

/// The predefined functions, whose names can't be defined.
pub const FUNCTIONS: &[Functions] = &[
    Functions {
        title: "Powers and Logarithms",
        functions: &[
            f("sqrt", "sqrt(x)", "Square Root"),
            f("exp", "exp(x)", "Exponential Function"),
            f("ln", "ln(x)", "Natural Logarithm"),
            f("log", "log(x)", "Logarithm to Base 10"),
            f("log", "log(x, b)", "Logarithm to Base b"),
        ],
    },
    Functions {
        title: "Trigonometry",
        functions: &[
            f("sin", "sin(x)", "Sine"),
            f("cos", "cos(x)", "Cosine"),
            f("tan", "tan(x)", "Tangent"),
            f("asin", "asin(x)", "Inverse Sine"),
            f("acos", "acos(x)", "Inverse Cosine"),
            f("atan", "atan(x)", "Inverse Tangent"),
            f("atan2", "atan2(y, x)", "Angle of the Point (x, y)"),
            f("sinh", "sinh(x)", "Hyperbolic Sine"),
            f("cosh", "cosh(x)", "Hyperbolic Cosine"),
            f("tanh", "tanh(x)", "Hyperbolic Tangent"),
        ],
    },
    Functions {
        title: "Rounding and Comparing",
        functions: &[
            f("round", "round(x)", "Nearest Whole Number"),
            f("round", "round(x, n)", "Rounded to n Decimals"),
            f("floor", "floor(x)", "Next Whole Number Down"),
            f("ceil", "ceil(x)", "Next Whole Number Up"),
            f("mod", "mod(a, b)", "Remainder of a/b"),
            f("min", "min(a, b, …)", "Least Value, Also of a Vector"),
            f("max", "max(a, b, …)", "Greatest Value, Also of a Vector"),
        ],
    },
    Functions {
        title: "Complex Numbers",
        functions: &[
            f("abs", "abs(z)", "Absolute Value, Magnitude"),
            f("arg", "arg(z)", "Angle"),
            f("Re", "Re(z)", "Real Part"),
            f("Im", "Im(z)", "Imaginary Part"),
        ],
    },
    Functions {
        title: "Vectors and Matrices",
        functions: &[
            f("transpose", "transpose(A)", "Transpose"),
            f("det", "det(A)", "Determinant"),
            f("norm", "norm(v)", "Length of a Vector"),
            f("dot", "dot(a, b)", "Dot Product"),
            f("cross", "cross(a, b)", "Cross Product"),
            f("sum", "sum(v)", "Sum of the Elements"),
            f("product", "product(v)", "Product of the Elements"),
            f("count", "count(v)", "Number of Elements"),
        ],
    },
    Functions {
        title: "Data",
        functions: &[
            f("mean", "mean(v)", "Mean"),
            f("stdev", "stdev(v)", "Standard Deviation of a Sample"),
            f(
                "interp",
                "interp(x, X, Y)",
                "Value Between Points of a Table",
            ),
        ],
    },
    Functions {
        title: "Sums and Calculus",
        functions: &[
            f("sum", "sum(k^2 for k in 1..n)", "Sum"),
            f("product", "product(k for k in 1..n)", "Product"),
            f("integral", "integral(x^2 for x in a..b)", "Integral"),
            f("derivative", "derivative(f(x), x)", "Derivative"),
            f(
                "derivative",
                "derivative(f(x), x, 2)",
                "Second Derivative, Up to 4th",
            ),
            f("root", "root(f(x) for x in a..b)", "First Zero in a Range"),
        ],
    },
];

/// A unit with the names it can be written by, the usual one first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unit {
    pub names: &'static [&'static str],
    pub about: &'static str,
    /// It with a usual prefix, if it takes any.
    pub prefixed: Option<&'static str>,
}

/// The units of one quantity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Units {
    pub quantity: &'static str,
    pub units: &'static [Unit],
}

const fn u(names: &'static [&'static str], about: &'static str) -> Unit {
    Unit {
        names,
        about,
        prefixed: None,
    }
}

/// A unit that takes prefixes, as in `prefixed`.
const fn si(names: &'static [&'static str], prefixed: &'static str, about: &'static str) -> Unit {
    Unit {
        names,
        about,
        prefixed: Some(prefixed),
    }
}

/// The units, by what they measure.
pub const UNITS: &[Units] = &[
    Units {
        quantity: "Length",
        units: &[
            si(&["m"], "km", "Meter"),
            u(&["in"], "Inch"),
            u(&["ft"], "Foot"),
            u(&["yd"], "Yard"),
            u(&["mi"], "Mile"),
            u(&["nmi"], "Nautical Mile"),
        ],
    },
    Units {
        quantity: "Area and Volume",
        units: &[
            u(&["ha"], "Hectare"),
            si(&["L", "l"], "mL", "Liter"),
            u(&["gal"], "Gallon (US)"),
        ],
    },
    Units {
        quantity: "Mass",
        units: &[
            si(&["g"], "kg", "Gram"),
            u(&["t"], "Tonne"),
            u(&["lb"], "Pound"),
            u(&["oz"], "Ounce"),
        ],
    },
    Units {
        quantity: "Time and Frequency",
        units: &[
            si(&["s"], "ms", "Second"),
            u(&["min"], "Minute"),
            u(&["h"], "Hour"),
            u(&["d"], "Day"),
            si(&["Hz"], "kHz", "Hertz"),
        ],
    },
    Units {
        quantity: "Speed",
        units: &[u(&["mph"], "Miles per Hour"), u(&["kn"], "Knot")],
    },
    Units {
        quantity: "Angle",
        units: &[
            si(&["rad"], "mrad", "Radian"),
            u(&["°", "deg"], "Degree"),
            u(&["sr"], "Steradian"),
        ],
    },
    Units {
        quantity: "Ratio",
        units: &[u(&["%"], "Percent")],
    },
    Units {
        quantity: "Force and Pressure",
        units: &[
            si(&["N"], "kN", "Newton"),
            u(&["lbf"], "Pound-Force"),
            si(&["Pa"], "kPa", "Pascal"),
            si(&["bar"], "mbar", "Bar"),
            u(&["atm"], "Standard Atmosphere"),
            u(&["mmHg"], "Millimeter of Mercury"),
            u(&["psi"], "Pound-Force per Square Inch"),
        ],
    },
    Units {
        quantity: "Energy and Power",
        units: &[
            si(&["J"], "kJ", "Joule"),
            si(&["Wh"], "kWh", "Watt-Hour"),
            si(&["eV"], "MeV", "Electronvolt"),
            si(&["cal"], "kcal", "Calorie"),
            u(&["BTU"], "British Thermal Unit"),
            si(&["W"], "kW", "Watt"),
            u(&["hp"], "Horsepower"),
        ],
    },
    Units {
        quantity: "Temperature",
        units: &[
            si(&["K"], "mK", "Kelvin"),
            u(&["°C", "degC"], "Degree Celsius"),
            u(&["°F", "degF"], "Degree Fahrenheit"),
        ],
    },
    Units {
        quantity: "Electricity and Magnetism",
        units: &[
            si(&["A"], "mA", "Ampere"),
            si(&["V"], "mV", "Volt"),
            // The Greek letter, and Unicode's ohm sign.
            si(&["\u{3A9}", "\u{2126}", "ohm"], "k\u{3A9}", "Ohm"),
            si(&["S"], "mS", "Siemens"),
            si(&["C"], "\u{B5}C", "Coulomb"),
            si(&["Ah"], "mAh", "Ampere-Hour"),
            si(&["F"], "\u{B5}F", "Farad"),
            si(&["H"], "mH", "Henry"),
            si(&["Wb"], "mWb", "Weber"),
            si(&["T"], "mT", "Tesla"),
        ],
    },
    Units {
        quantity: "Information",
        units: &[si(&["B"], "MB", "Byte"), si(&["bit"], "Mbit", "Bit")],
    },
    Units {
        quantity: "Light, Radiation, and Substance",
        units: &[
            si(&["cd"], "mcd", "Candela"),
            si(&["lm"], "klm", "Lumen"),
            si(&["lx"], "klx", "Lux"),
            si(&["Bq"], "MBq", "Becquerel"),
            si(&["Gy"], "mGy", "Gray"),
            si(&["Sv"], "mSv", "Sievert"),
            si(&["mol"], "mmol", "Mole"),
        ],
    },
];

/// A prefix with the letters it can be written by, the usual one first, and its power of ten,
/// or of two in [`BINARY_PREFIXES`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prefix {
    pub names: &'static [&'static str],
    pub about: &'static str,
    pub power: i32,
}

const fn p(names: &'static [&'static str], about: &'static str, power: i32) -> Prefix {
    Prefix {
        names,
        about,
        power,
    }
}

/// The prefixes, the largest first.
pub const PREFIXES: &[Prefix] = &[
    p(&["Q"], "Quetta", 30),
    p(&["R"], "Ronna", 27),
    p(&["Y"], "Yotta", 24),
    p(&["Z"], "Zetta", 21),
    p(&["E"], "Exa", 18),
    p(&["P"], "Peta", 15),
    p(&["T"], "Tera", 12),
    p(&["G"], "Giga", 9),
    p(&["M"], "Mega", 6),
    p(&["k"], "Kilo", 3),
    p(&["h"], "Hecto", 2),
    p(&["da"], "Deca", 1),
    p(&["d"], "Deci", -1),
    p(&["c"], "Centi", -2),
    p(&["m"], "Milli", -3),
    // The micro sign, and the Greek letter.
    p(&["\u{B5}", "\u{3BC}", "u"], "Micro", -6),
    p(&["n"], "Nano", -9),
    p(&["p"], "Pico", -12),
    p(&["f"], "Femto", -15),
    p(&["a"], "Atto", -18),
    p(&["z"], "Zepto", -21),
    p(&["y"], "Yocto", -24),
    p(&["r"], "Ronto", -27),
    p(&["q"], "Quecto", -30),
];

/// The prefixes that only bytes and bits take, the largest first.
pub const BINARY_PREFIXES: &[Prefix] = &[
    p(&["Ei"], "Exbi", 60),
    p(&["Pi"], "Pebi", 50),
    p(&["Ti"], "Tebi", 40),
    p(&["Gi"], "Gibi", 30),
    p(&["Mi"], "Mebi", 20),
    p(&["Ki"], "Kibi", 10),
];

/// `text` in the language's syntax, a unit or a number with one, as it is usually printed:
/// `6.62e-34 J*s` as `6.62×10⁻³⁴ J·s`.
pub fn printed(text: &str) -> String {
    let text = text.replace("*10^", "×10^");
    let mut shown = String::new();
    let mut chars = text.chars().peekable();
    let mut raised = false;
    while let Some(c) = chars.next() {
        let before = shown.chars().next_back();
        let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
        raised &= c == '-' || c.is_ascii_digit();
        match c {
            '^' => raised = true,
            // An exponent, not a name.
            'e' if digit(before)
                && (digit(chars.peek().copied()) || chars.peek() == Some(&'-')) =>
            {
                shown.push_str("×10");
                raised = true;
            }
            '-' if raised => shown.push('⁻'),
            c if raised => shown.push(superscript(c)),
            '*' => shown.push('·'),
            c => shown.push(c),
        }
    }
    shown
}

/// The digit `c` raised.
fn superscript(c: char) -> char {
    const DIGITS: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    c.to_digit(10).map_or(c, |digit| DIGITS[digit as usize])
}

/// `names` as shown: without those that look like one before (the ohm sign and Ω).
pub fn shown(names: &[&str]) -> String {
    let names = names
        .iter()
        .filter(|n| !["\u{2126}", "\u{3BC}"].contains(n));
    names.copied().collect::<Vec<_>>().join(", ")
}
