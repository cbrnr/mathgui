//! Matrices: their elements by rows, each a number with a dimension of its own, and what
//! needs a matrix as a whole: products, determinants, inverses and powers.
//!
//! A row vector is a matrix of one row, a column vector one of one column, and a matrix of
//! one element is that number ([`Matrix::into_value`]). A 0 without a unit fits elements of
//! any unit, so a stiffness matrix can be written with plain zeros.

use std::sync::Arc;

use num_complex::Complex64;

use crate::ast::Op;
use crate::builtins::unit_text;
use crate::eval::arithmetic;
use crate::units::Dim;
use crate::value::{Scalar, Value};

/// A matrix of at least one element.
#[derive(Clone, Debug, PartialEq)]
pub struct Matrix {
    rows: usize,
    columns: usize,
    /// Row after row; shared by copies, so that a name's value is had without copying it.
    elements: Arc<[Scalar]>,
}

/// A pivot this small beside the largest of its row and column is rounding: the matrix
/// is singular.
const SINGULAR: f64 = 1e-14;

/// How many elements a range, loops, or a product may make, so that a slip such as a tiny step or
/// a column times a row fails at once.
pub(crate) const MAX_ELEMENTS: usize = 1_000_000;

pub(crate) const TOO_MANY: &str = "that would be more than a million elements";

impl Matrix {
    /// The matrix of `rows` rows with `elements`, row after row.
    pub fn new(rows: usize, columns: usize, elements: Vec<Scalar>) -> Matrix {
        debug_assert_eq!(rows * columns, elements.len());
        Matrix {
            rows,
            columns,
            elements: elements.into(),
        }
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub fn elements(&self) -> &[Scalar] {
        &self.elements
    }

    /// The element in `row` and `column`, both from 0.
    pub fn at(&self, row: usize, column: usize) -> Scalar {
        self.elements[row * self.columns + column]
    }

    /// Whether it has one row or one column.
    pub fn is_vector(&self) -> bool {
        self.rows == 1 || self.columns == 1
    }

    /// Whether `other` has as many rows and columns.
    pub fn same_shape(&self, other: &Matrix) -> bool {
        (self.rows, self.columns) == (other.rows, other.columns)
    }

    /// The elements in these `rows` and `columns`, both from 0.
    pub fn part(&self, rows: &[usize], columns: &[usize]) -> Matrix {
        let elements = rows
            .iter()
            .flat_map(|&row| columns.iter().map(move |&column| self.at(row, column)))
            .collect();
        Matrix::new(rows.len(), columns.len(), elements)
    }

    /// The matrix as a value: the number if it has only one element.
    pub fn into_value(self) -> Value {
        match self.elements[..] {
            [only] => Value::Scalar(only),
            _ => Value::Matrix(self),
        }
    }

    /// What messages call it: "a row vector of 3", "a column vector of 2", "a 2×3 matrix".
    pub fn describe(&self) -> String {
        match (self.rows, self.columns) {
            (1, n) => format!("a row vector of {n}"),
            (n, 1) => format!("a column vector of {n}"),
            (m, n) => format!("a {m}\u{D7}{n} matrix"),
        }
    }

    /// The matrix of what `f` gives for each element.
    pub fn map<E>(&self, f: impl FnMut(Scalar) -> Result<Scalar, E>) -> Result<Matrix, E> {
        let elements = self
            .elements
            .iter()
            .copied()
            .map(f)
            .collect::<Result<_, _>>()?;
        Ok(Matrix::new(self.rows, self.columns, elements))
    }

    pub fn transposed(&self) -> Matrix {
        let elements = (0..self.columns)
            .flat_map(|column| (0..self.rows).map(move |row| self.at(row, column)))
            .collect();
        Matrix::new(self.columns, self.rows, elements)
    }

    /// The sum or difference (`op`) of two matrices of one shape.
    pub fn plus(&self, op: Op, other: &Matrix) -> Result<Matrix, String> {
        let elements = self
            .elements
            .iter()
            .zip(other.elements())
            .map(|(&a, &b)| add(op, a, b))
            .collect::<Result<_, _>>()?;
        Ok(Matrix::new(self.rows, self.columns, elements))
    }

    /// The matrix put together from `blocks`, row after row of them: those in a row go side by
    /// side, the rows below each other. An error comes with the place of the block that
    /// doesn't fit.
    pub fn joined(blocks: &[Vec<Matrix>]) -> Result<Matrix, ((usize, usize), String)> {
        let mut elements = Vec::new();
        let (mut rows, mut columns) = (0, 0);
        for (i, side_by_side) in blocks.iter().enumerate() {
            let Some(first) = side_by_side.first() else {
                continue;
            };
            if let Some(j) = side_by_side.iter().position(|b| b.rows != first.rows) {
                let message = format!(
                    "{} can't be beside {}: they need the same number of rows",
                    side_by_side[j].name(),
                    first.name()
                );
                return Err(((i, j), message));
            }
            let width = side_by_side.iter().map(|b| b.columns).sum();
            if i > 0 && width != columns {
                let message = format!(
                    "a row with {width} columns can't be below one with {columns}: they need the \
                     same number of columns"
                );
                return Err(((i, 0), message.replace("with 1 columns", "with 1 column")));
            }
            columns = width;
            for row in 0..first.rows {
                for block in side_by_side {
                    let start = row * block.columns;
                    elements.extend_from_slice(&block.elements[start..start + block.columns]);
                }
            }
            rows += first.rows;
        }
        Ok(Matrix::new(rows, columns, elements))
    }

    /// As [`Matrix::describe`], but "a number" for one element.
    fn name(&self) -> String {
        match self.elements.len() {
            1 => "a number".into(),
            _ => self.describe(),
        }
    }

    /// The dimension all its elements have but plain zeros, if they have one.
    pub fn dim(&self) -> Option<Dim> {
        let mut dims = self.elements.iter().filter(|e| !e.is_plain_zero());
        let dim = dims.next().map_or(Dim::NONE, |e| e.dim);
        dims.all(|e| e.dim == dim).then_some(dim)
    }

    /// The matrix product; `other` has as many rows as `self` has columns.
    pub fn times(&self, other: &Matrix) -> Result<Matrix, String> {
        if self.rows.saturating_mul(other.columns) > MAX_ELEMENTS {
            return Err(TOO_MANY.into());
        }
        // With one unit in each, the numbers alone are enough.
        let dim = match (self.dim(), other.dim()) {
            (Some(a), Some(b)) => a.times(b),
            _ => None,
        };
        // Its columns side by side in memory, which is several times faster.
        let columns = other.transposed();
        let mut elements = Vec::with_capacity(self.rows * other.columns);
        for row in self.elements.chunks(self.columns) {
            for column in columns.elements.chunks(columns.columns) {
                let pairs = row.iter().zip(column);
                let number: Complex64 = pairs.clone().map(|(a, b)| a.number * b.number).sum();
                elements.push(match dim {
                    Some(dim) if number.is_finite() && number != Complex64::from(0.0) => {
                        Scalar { number, dim }
                    }
                    // A plain 0, perhaps, or too large.
                    _ => sum_of_products(pairs.map(|(&a, &b)| (a, b)))?,
                });
            }
        }
        Ok(Matrix::new(self.rows, other.columns, elements))
    }

    /// The determinant of a square matrix.
    pub fn determinant(&self) -> Result<Scalar, String> {
        let units = Units::of(self).ok_or_else(|| units_differ("a determinant"))?;
        let mut dim = Dim::NONE;
        for part in units.rows.iter().chain(&units.columns) {
            dim = dim.times(part.0).ok_or_else(too_large)?;
        }
        let number = self
            .eliminate(false)
            .map_or(Complex64::from(0.0), |(determinant, _)| determinant);
        Ok(Scalar { number, dim })
    }

    /// The inverse of a square matrix.
    pub fn inverse(&self) -> Result<Matrix, String> {
        let units = Units::of(self).ok_or_else(|| units_differ("an inverse"))?;
        let (_, inverse) = self
            .eliminate(true)
            .ok_or("the matrix has no inverse: its determinant is 0")?;
        let n = self.rows;
        let mut elements = Vec::with_capacity(n * n);
        for row in 0..n {
            for column in 0..n {
                let (part, other) = (units.columns[row], units.rows[column]);
                // Elements between parts of the matrix that share no unit are 0.
                let element = if part.1 == other.1 {
                    let dim = part.0.times(other.0).and_then(|d| Dim::NONE.over(d));
                    Scalar {
                        number: inverse[row * n + column],
                        dim: dim.ok_or_else(too_large)?,
                    }
                } else {
                    Scalar::real(0.0)
                };
                elements.push(element);
            }
        }
        Ok(Matrix::new(n, n, elements))
    }

    /// A square matrix raised to the whole power `n`.
    pub fn power(&self, n: i32) -> Result<Matrix, String> {
        if n == 0 {
            if self.elements.iter().any(|e| !e.dim.is_none()) {
                return Err("only a matrix without units can be raised to the power 0".into());
            }
            let one = |i: usize| f64::from(u8::from(i.is_multiple_of(self.rows + 1)));
            let elements = (0..self.elements.len()).map(|i| Scalar::real(one(i)));
            return Ok(Matrix::new(self.rows, self.columns, elements.collect()));
        }
        let mut square = if n < 0 { self.inverse()? } else { self.clone() };
        let mut left = n.unsigned_abs();
        let mut product: Option<Matrix> = None;
        loop {
            if left % 2 == 1 {
                product = Some(match product {
                    Some(product) => product.times(&square)?,
                    None => square.clone(),
                });
            }
            left /= 2;
            match product {
                Some(product) if left == 0 => return Ok(product),
                _ => square = square.times(&square)?,
            }
        }
    }

    /// Gauss-Jordan elimination of the numbers of a square matrix, without their units: the
    /// determinant, and the inverse's elements if `inverse` asks for them; `None` if the
    /// matrix is singular.
    fn eliminate(&self, inverse: bool) -> Option<(Complex64, Vec<Complex64>)> {
        let n = self.rows;
        let zero = Complex64::from(0.0);
        let mut a: Vec<Complex64> = self.elements.iter().map(|e| e.number).collect();
        // Rows and columns scaled to one size, so that elements in different units compare;
        // by powers of 2, which are exact.
        let scale = |largest: f64| (largest > 0.0).then(|| largest.log2().floor().exp2());
        let mut row_scales = Vec::with_capacity(n);
        for row in a.chunks_mut(n) {
            let by = scale(row.iter().fold(0.0, |m: f64, z| m.max(z.norm())))?;
            row.iter_mut().for_each(|z| *z /= by);
            row_scales.push(by);
        }
        let mut column_scales = Vec::with_capacity(n);
        for column in 0..n {
            let by = scale((0..n).fold(0.0, |m: f64, row| m.max(a[row * n + column].norm())))?;
            (0..n).for_each(|row| a[row * n + column] /= by);
            column_scales.push(by);
        }
        let mut b = vec![zero; if inverse { n * n } else { 0 }];
        if inverse {
            (0..n).for_each(|i| b[i * n + i] = Complex64::from(1.0));
        }
        let mut determinant = Complex64::from(1.0);
        for step in 0..n {
            let size = |row: &usize| a[row * n + step].norm();
            let pivot = (step..n).max_by(|i, j| size(i).total_cmp(&size(j)))?;
            if size(&pivot) <= SINGULAR {
                return None;
            }
            if pivot != step {
                (0..n).for_each(|k| a.swap(pivot * n + k, step * n + k));
                if inverse {
                    (0..n).for_each(|k| b.swap(pivot * n + k, step * n + k));
                }
                determinant = -determinant;
            }
            let by = a[step * n + step];
            determinant *= by * row_scales[step] * column_scales[step];
            // For the determinant alone, the rows below are enough.
            for row in (0..n).filter(|&row| row > step || inverse && row != step) {
                let factor = divide(a[row * n + step], by);
                if factor == zero {
                    continue;
                }
                for k in step..n {
                    let above = a[step * n + k];
                    a[row * n + k] -= factor * above;
                }
                for k in 0..if inverse { n } else { 0 } {
                    let above = b[step * n + k];
                    b[row * n + k] -= factor * above;
                }
            }
        }
        for (i, element) in b.iter_mut().enumerate() {
            let (row, column) = (i / n, i % n);
            *element = divide(*element, a[row * n + row]) / column_scales[row] / row_scales[column];
        }
        Some((determinant, b))
    }
}

/// The units of a square matrix's elements as products of one unit for each row and one for
/// each column, as those of a system of equations are.
struct Units {
    /// The unit of each row, and the part of the matrix it is in: parts share no element
    /// but plain zeros.
    rows: Vec<(Dim, usize)>,
    columns: Vec<(Dim, usize)>,
}

impl Units {
    /// The units of `matrix`; `None` if its elements' units are no such products, so that
    /// its determinant would add up different ones.
    fn of(matrix: &Matrix) -> Option<Units> {
        let n = matrix.rows;
        let mut rows: Vec<Option<(Dim, usize)>> = vec![None; n];
        let mut columns: Vec<Option<(Dim, usize)>> = vec![None; n];
        for part in 0..n {
            if rows[part].is_some() {
                continue;
            }
            rows[part] = Some((Dim::NONE, part));
            // From the rows known to their columns and back, until nothing is new.
            loop {
                let mut found = false;
                for i in 0..n * n {
                    let (row, column) = (i / n, i % n);
                    let element = matrix.elements[i];
                    if element.is_plain_zero() {
                        continue;
                    }
                    match (rows[row], columns[column]) {
                        (Some((dim, part)), None) => {
                            columns[column] = Some((element.dim.over(dim)?, part));
                            found = true;
                        }
                        (None, Some((dim, part))) => {
                            rows[row] = Some((element.dim.over(dim)?, part));
                            found = true;
                        }
                        (Some((a, _)), Some((b, _))) if a.times(b)? != element.dim => return None,
                        _ => {}
                    }
                }
                if !found {
                    break;
                }
            }
        }
        // A column of plain zeros is in no part.
        let known = |parts: Vec<Option<(Dim, usize)>>| {
            parts
                .into_iter()
                .map(|p| p.unwrap_or((Dim::NONE, n)))
                .collect()
        };
        Some(Units {
            rows: known(rows),
            columns: known(columns),
        })
    }
}

fn units_differ(what: &str) -> String {
    format!("the elements' units don't go together in {what}")
}

fn too_large() -> String {
    "the unit's power is too large".into()
}

/// `a / b`, exactly real where both are.
fn divide(a: Complex64, b: Complex64) -> Complex64 {
    if a.im == 0.0 && b.im == 0.0 {
        Complex64::from(a.re / b.re)
    } else {
        a / b
    }
}

/// The sum or difference (`op`) of two elements, a plain 0 fitting any unit.
pub fn add(op: Op, a: Scalar, b: Scalar) -> Result<Scalar, String> {
    let fit = |zero: Scalar, other: Scalar| {
        if zero.is_plain_zero() {
            Scalar {
                dim: other.dim,
                ..zero
            }
        } else {
            zero
        }
    };
    arithmetic(op, fit(a, b), fit(b, a)).map_err(|e| e.to_string())
}

/// The products of `pairs` added up, those with a plain 0 left out.
pub fn sum_of_products(pairs: impl Iterator<Item = (Scalar, Scalar)>) -> Result<Scalar, String> {
    let mut sum: Option<Scalar> = None;
    for (a, b) in pairs.filter(|(a, b)| !a.is_plain_zero() && !b.is_plain_zero()) {
        let product = arithmetic(Op::Mul, a, b).map_err(|e| e.to_string())?;
        sum = Some(match sum {
            Some(sum) if sum.dim != product.dim => {
                return Err(format!(
                    "the products of the elements are in {} and {}, which can't be added",
                    unit_text(sum.dim),
                    unit_text(product.dim)
                ));
            }
            Some(sum) => arithmetic(Op::Add, sum, product).map_err(|e| e.to_string())?,
            None => product,
        });
    }
    Ok(sum.unwrap_or(Scalar::real(0.0)))
}
