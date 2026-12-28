//! Backslash commands, as in LaTeX, for characters that keyboards lack: `\alpha` is α,
//! `\Delta` is Δ. A command is only ever a character, never a structure or a function:
//! a root is `sqrt`. `\angle` is ∠, the angle sign of `5∠30°`. Text mode's syntax reads them; graphical mode turns them into their
//! characters as they are typed.

/// The Greek letters by their names: the lowercase ones, and the capitals that differ from
/// Latin letters.
const GREEK: &[(&str, char)] = &[
    ("alpha", 'α'),
    ("beta", 'β'),
    ("gamma", 'γ'),
    ("delta", 'δ'),
    ("epsilon", 'ε'),
    ("varepsilon", 'ε'),
    ("zeta", 'ζ'),
    ("eta", 'η'),
    ("theta", 'θ'),
    ("vartheta", 'ϑ'),
    ("iota", 'ι'),
    ("kappa", 'κ'),
    ("lambda", 'λ'),
    ("mu", 'μ'),
    ("nu", 'ν'),
    ("xi", 'ξ'),
    ("omicron", 'ο'),
    ("pi", 'π'),
    ("rho", 'ρ'),
    ("sigma", 'σ'),
    ("tau", 'τ'),
    ("upsilon", 'υ'),
    ("phi", 'φ'),
    ("varphi", 'φ'),
    ("chi", 'χ'),
    ("psi", 'ψ'),
    ("omega", 'ω'),
    ("Gamma", 'Γ'),
    ("Delta", 'Δ'),
    ("Theta", 'Θ'),
    ("Lambda", 'Λ'),
    ("Xi", 'Ξ'),
    ("Pi", 'Π'),
    ("Sigma", 'Σ'),
    ("Upsilon", 'Υ'),
    ("Phi", 'Φ'),
    ("Psi", 'Ψ'),
    ("Omega", 'Ω'),
];

/// The angle sign, between a magnitude and an angle: `5∠30°`. `@` types it.
pub const ANGLE: char = '\u{2220}';

/// The transpose of the matrix before it, `A⊤`, drawn as a raised T; text mode prints
/// `transpose(A)`.
pub const TRANSPOSE: char = '\u{22A4}';

/// `.*` as one character: each element times the other's.
pub const EACH_TIMES: char = '\u{2299}';

/// `..` as one character: the numbers from the one before it to the one after it.
pub const RANGE: char = '\u{2025}';

/// `in` as one character, in a sum's lower limit: `k∈v`.
pub const ELEMENT_OF: char = '\u{2208}';

/// `->` as one character: an arrow of a plot.
pub const ARROW: char = '\u{2192}';

/// The key that makes an integral in graphical mode.
pub const INTEGRAL: char = '\u{222B}';

/// The key that makes a derivative in graphical mode.
pub const DERIVATIVE_KEY: char = '\u{2202}';

/// `./` as one character: each element divided by the other's.
pub const EACH_OVER: char = '\u{2298}';

/// The character the command `name` (written after a backslash) stands for, if any.
pub fn command(name: &str) -> Option<char> {
    if name == "angle" {
        return Some(ANGLE);
    }
    GREEK.iter().find(|(n, _)| *n == name).map(|&(_, c)| c)
}

/// The name of the Greek letter `c`, as a command writes it.
pub fn letter_name(c: char) -> Option<&'static str> {
    GREEK.iter().find(|(_, l)| *l == c).map(|&(n, _)| n)
}
