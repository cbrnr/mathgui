//! Backslash commands, as in LaTeX, for characters that keyboards lack: `\alpha` is α,
//! `\Delta` is Δ. A command is only ever a character, never a structure or a function:
//! a root is `sqrt`. `\angle` is ∠, the angle sign of `5∠30°`. Text mode's syntax reads them; graphical mode turns them into their
//! characters as they are typed.

use std::ops::Range;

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

/// `.+` as one character: added to each element.
pub const EACH_PLUS: char = '\u{2295}';

/// `.-` as one character: subtracted from each element.
pub const EACH_MINUS: char = '\u{2296}';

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

/// Whether more letters could make `name` a command: `alph`, and nothing yet.
pub fn begins_command(name: &str) -> bool {
    let mut names = GREEK.iter().map(|(n, _)| *n).chain(["angle"]);
    names.any(|n| n.starts_with(name))
}

/// The backslashes in `text` with the letters after them that are no command, as ranges of
/// characters, and whether more letters could make them one.
pub fn unfinished(text: &str) -> Vec<(Range<usize>, bool)> {
    let mut found = Vec::new();
    let mut chars = text.chars().enumerate().peekable();
    while let Some((start, c)) = chars.next() {
        if c != '\\' {
            continue;
        }
        let mut name = String::new();
        while let Some((_, c)) = chars.next_if(|(_, c)| c.is_ascii_alphabetic()) {
            name.push(c);
        }
        if command(&name).is_none() {
            found.push((start..start + 1 + name.len(), begins_command(&name)));
        }
    }
    found
}

/// Whether `text`, up to the caret, ends with a command still being typed.
pub fn is_typing(text: &str) -> bool {
    let end = text.chars().count();
    unfinished(text)
        .last()
        .is_some_and(|(place, begins)| *begins && place.end == end)
}

/// The name of the Greek letter `c`, as a command writes it.
pub fn letter_name(c: char) -> Option<&'static str> {
    GREEK.iter().find(|(_, l)| *l == c).map(|&(n, _)| n)
}
