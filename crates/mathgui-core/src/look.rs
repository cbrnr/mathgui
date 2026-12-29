//! How a worksheet looks: how its results are rounded and written, the letter of the
//! imaginary unit, the decimal mark, and whether units are set apart. It is the document's, kept in its file, so
//! that it looks the same wherever it is opened.

use std::fmt;

use crate::pages::{Margins, PageSize};
use crate::typeset::ImaginaryUnit;

/// What the Worksheet Format window sets: a worksheet's pages and its look.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorksheetFormat {
    pub page_size: PageSize,
    pub margins: Margins,
    pub look: Look,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub results: ResultFormat,
    /// The letter formulas and results show the imaginary unit as.
    pub imaginary: ImaginaryUnit,
    pub decimal: DecimalMark,
    /// Whether units are drawn in a muted color, apart from names.
    pub muted_units: bool,
}

/// What a file has that says nothing of it.
impl Default for Look {
    fn default() -> Look {
        Look {
            results: ResultFormat::default(),
            imaginary: ImaginaryUnit::I,
            decimal: DecimalMark::Point,
            muted_units: true,
        }
    }
}

impl Look {
    /// How formulas are written that aren't being edited.
    pub fn notation(&self) -> Notation {
        Notation {
            imaginary: self.imaginary,
            decimal: self.decimal,
        }
    }
}

/// What formulas and results are drawn with, of what can be written in more than one way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Notation {
    pub imaginary: ImaginaryUnit,
    pub decimal: DecimalMark,
}

/// What numbers are drawn with before their decimal places. It is only drawn: a formula's text
/// and its tree always have a point, and it shows as one while it is edited.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DecimalMark {
    #[default]
    Point,
    /// With it, semicolons are drawn between arguments, `f(1,5; 2)`.
    Comma,
}

impl DecimalMark {
    pub const ALL: [DecimalMark; 2] = [DecimalMark::Point, DecimalMark::Comma];

    pub fn label(self) -> &'static str {
        match self {
            DecimalMark::Point => "Point",
            DecimalMark::Comma => "Comma",
        }
    }

    /// How files and settings name it.
    pub fn name(self) -> &'static str {
        match self {
            DecimalMark::Point => "point",
            DecimalMark::Comma => "comma",
        }
    }

    pub fn from_name(name: &str) -> Option<DecimalMark> {
        DecimalMark::ALL.into_iter().find(|m| m.name() == name)
    }

    /// `number`, written with a point, with this mark.
    pub fn write(self, number: &str) -> String {
        match self {
            DecimalMark::Point => number.to_owned(),
            DecimalMark::Comma => number.replace('.', ","),
        }
    }
}

/// How results are written. Only what is shown is rounded: later formulas compute with the
/// full value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResultFormat {
    pub rounding: Rounding,
    pub powers: Powers,
    /// Whether a result without a unit asked for takes an SI prefix that suits it: 12.5 kN,
    /// not 12500 N. With [`Powers::Scientific`] none does.
    pub prefixes: bool,
}

/// When results are written with a power of ten. 10⁰ is always left out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Powers {
    /// Only very large and very small numbers: 3910, 2.5·10¹⁰.
    #[default]
    Automatic,
    /// All, with one digit before the point: 3.91·10³.
    Scientific,
    /// In steps of three, as the SI prefixes: 23.5·10⁻³.
    Engineering,
    /// None: 25000000000. From 10²¹ up and below 10⁻²¹ there is one all the same, as nobody
    /// counts that many zeros.
    Never,
}

impl Powers {
    pub const ALL: [Powers; 4] = [
        Powers::Automatic,
        Powers::Scientific,
        Powers::Engineering,
        Powers::Never,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Powers::Automatic => "Automatic",
            Powers::Scientific => "Scientific",
            Powers::Engineering => "Engineering",
            Powers::Never => "Never",
        }
    }

    /// How files and settings name it.
    pub fn name(self) -> &'static str {
        match self {
            Powers::Automatic => "automatic",
            Powers::Scientific => "scientific",
            Powers::Engineering => "engineering",
            Powers::Never => "plain",
        }
    }

    pub fn from_name(name: &str) -> Option<Powers> {
        Powers::ALL.into_iter().find(|p| p.name() == name)
    }
}

/// What results are rounded to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Rounding {
    /// This many significant digits, zeros at the end left out: 2.5.
    Digits(u8),
    /// This many decimal places, all shown: 2.50.
    Decimals(u8),
}

impl Default for Rounding {
    fn default() -> Rounding {
        Rounding::Digits(6)
    }
}

impl Rounding {
    /// How many digits or decimal places there are at most: about what a value has.
    pub const MOST: u8 = 15;

    /// Reads what [`fmt::Display`] writes, from the count and the kind: `4`, `digits`.
    pub fn parse(count: &str, kind: &str) -> Result<Rounding, String> {
        match (kind, count.parse::<u8>().ok()) {
            ("digits", Some(n @ 1..=Rounding::MOST)) => Ok(Rounding::Digits(n)),
            ("decimals", Some(n @ 0..=Rounding::MOST)) => Ok(Rounding::Decimals(n)),
            _ => Err(format!(
                "{} is not how results are rounded (6 digits or 2 decimals)",
                format!("{count} {kind}").trim()
            )),
        }
    }
}

impl fmt::Display for Rounding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Rounding::Digits(n) => write!(f, "{n} digits"),
            Rounding::Decimals(n) => write!(f, "{n} decimals"),
        }
    }
}

impl ResultFormat {
    /// Reads what [`fmt::Display`] writes: `4 digits`, `2 decimals engineering prefixes`.
    pub fn parse(text: &str) -> Result<ResultFormat, String> {
        let mut words = text.split_whitespace();
        let count = words.next().unwrap_or_default();
        let kind = words.next().unwrap_or_default();
        let rounding = Rounding::parse(count, kind)?;
        let mut format = ResultFormat {
            rounding,
            ..ResultFormat::default()
        };
        for word in words {
            match word {
                "prefixes" => format.prefixes = true,
                _ => {
                    format.powers = Powers::from_name(word)
                        .ok_or_else(|| format!("{word} has no meaning here"))?;
                }
            }
        }
        Ok(format)
    }
}

/// As the file and the settings keep it.
impl fmt::Display for ResultFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.rounding)?;
        if self.powers != Powers::default() {
            write!(f, " {}", self.powers.name())?;
        }
        if self.prefixes {
            f.write_str(" prefixes")?;
        }
        Ok(())
    }
}
