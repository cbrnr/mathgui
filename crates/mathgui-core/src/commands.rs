//! Backslash commands, as in LaTeX, for characters that keyboards lack: `\alpha` is α,
//! `\Delta` is Δ. A command is only ever a character, never a structure or a function:
//! a root is `sqrt`. Text mode's syntax reads them; graphical mode turns them into their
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

/// The character the command `name` (written after a backslash) stands for, if any.
pub fn command(name: &str) -> Option<char> {
    GREEK.iter().find(|(n, _)| *n == name).map(|&(_, c)| c)
}

/// The name of the Greek letter `c`, as a command writes it.
pub fn letter_name(c: char) -> Option<&'static str> {
    GREEK.iter().find(|(_, l)| *l == c).map(|&(n, _)| n)
}
