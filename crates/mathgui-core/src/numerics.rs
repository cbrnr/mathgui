//! Integrals, derivatives and roots of functions known only by their values.
//!
//! Each function here takes the function as a closure that may fail; what it fails with ends
//! the calculation, but for [`root`], which looks elsewhere.

use num_complex::Complex64;

/// How exact an integral is tried to be, relative to itself.
const EXACT: f64 = 1e-11;

/// How exact an integral has to be, relative to itself: more than what results show.
const ENOUGH: f64 = 1e-7;

/// How exact an integral can be relative to that of the function's magnitude, which it is only
/// a small part of where positive and negative parts cancel; and how exact it has to be.
const CANCELED: f64 = 1e-13;
const CANCELED_ENOUGH: f64 = 1e-10;

/// How many pieces an integral begins with, so that a narrow peak isn't missed; an even
/// number, as a function such as `sin(x)/x` often has no value in the middle.
const PIECES: usize = 8;

/// How narrow a piece can get, relative to the whole.
const NARROWEST: f64 = 1e-100;

/// How near the ends of an integral a jump is looked for, relative to the nearest node.
const NEAR_END: f64 = 1e-9;

/// How many pieces an integral is cut into at most.
const MOST_PIECES: usize = 3000;

/// The nodes of the Gauss-Kronrod rule of 15 points from the outermost to the middle one, and
/// their weights. Every second one, from the second, is a node of Gauss's rule of 7 points.
const NODES: [f64; 8] = [
    0.991_455_371_120_812_6,
    0.949_107_912_342_758_5,
    0.864_864_423_359_769_1,
    0.741_531_185_599_394_4,
    0.586_087_235_467_691_1,
    0.405_845_151_377_397_2,
    0.207_784_955_007_898_47,
    0.0,
];
const KRONROD: [f64; 8] = [
    0.022_935_322_010_529_224,
    0.063_092_092_629_978_55,
    0.104_790_010_322_250_18,
    0.140_653_259_715_525_92,
    0.169_004_726_639_267_9,
    0.190_350_578_064_785_4,
    0.204_432_940_075_298_9,
    0.209_482_141_084_727_83,
];
const GAUSS: [f64; 4] = [
    0.129_484_966_168_869_7,
    0.279_705_391_489_276_64,
    0.381_830_050_505_118_9,
    0.417_959_183_673_469_4,
];

/// A piece of an integral: its value, about how wrong that is, and the integral of the
/// function's magnitude.
#[derive(Clone, Copy, Debug)]
struct Piece {
    from: f64,
    to: f64,
    value: Complex64,
    error: f64,
    magnitude: f64,
    /// The two places next to each other whose values differ the most.
    steepest: [(f64, Complex64); 2],
    /// The first and the last place, and the values there.
    ends: [(f64, Complex64); 2],
    /// How often it was halved.
    halvings: u32,
    /// Whether a jump was looked for between its first place and the last one before it.
    joined: bool,
}

fn piece<E>(
    f: &mut impl FnMut(f64) -> Result<Complex64, E>,
    from: f64,
    to: f64,
) -> Result<Piece, E> {
    // Halved first, so that the largest numbers don't overflow.
    let (middle, half) = (from / 2.0 + to / 2.0, to / 2.0 - from / 2.0);
    let zero = Complex64::new(0.0, 0.0);
    let (mut kronrod, mut gauss, mut magnitude) = (zero, zero, 0.0);
    // From one end to the other: the places, the values and their weights.
    let mut values = [(0.0, zero, 0.0); 15];
    for (i, (node, weight)) in NODES.into_iter().zip(KRONROD).enumerate() {
        let signs: &[f64] = if node == 0.0 { &[1.0] } else { &[-1.0, 1.0] };
        for sign in signs {
            let x = middle + sign * node * half;
            let value = f(x)?;
            kronrod += value * weight;
            magnitude += value.norm() * weight;
            if i % 2 == 1 {
                gauss += value * GAUSS[i / 2];
            }
            values[if *sign < 0.0 { i } else { 14 - i }] = (x, value, weight);
        }
    }
    // The difference of the rules is that of the worse one; how much better the other is
    // depends on how much the function varies (as in QUADPACK).
    let mean = kronrod / 2.0;
    let varies: f64 = values.iter().map(|(_, v, w)| (v - mean).norm() * w).sum();
    let difference = (kronrod - gauss).norm();
    let error = if varies > 0.0 && difference > 0.0 {
        difference.min(varies * (200.0 * difference / varies).powf(1.5))
    } else {
        difference
    };
    let steepest = values
        .windows(2)
        .map(|pair| [(pair[0].0, pair[0].1), (pair[1].0, pair[1].1)])
        .max_by(|a, b| apart(a).total_cmp(&apart(b)));
    Ok(Piece {
        from,
        to,
        steepest: steepest.unwrap_or([(from, zero), (to, zero)]),
        ends: [(values[0].0, values[0].1), (values[14].0, values[14].1)],
        halvings: 0,
        joined: false,
        value: kronrod * half,
        error: error * half.abs(),
        magnitude: magnitude * half.abs(),
    })
}

/// How much the values at two places differ.
fn apart(places: &[(f64, Complex64); 2]) -> f64 {
    (places[1].1 - places[0].1).norm()
}

/// Where `f` jumps between two `places`: the last place before the jump and the first one after
/// it, as near as numbers get; `None` if it is only steep there.
fn jump<E>(
    f: &mut impl FnMut(f64) -> Result<Complex64, E>,
    places: [(f64, Complex64); 2],
) -> Result<Option<[f64; 2]>, E> {
    let height = apart(&places);
    let [mut a, mut b] = places;
    loop {
        let x = a.0 / 2.0 + b.0 / 2.0;
        if x == a.0 || x == b.0 {
            return Ok(Some([a.0, b.0]));
        }
        let middle = (x, f(x)?);
        if apart(&[a, middle]) > apart(&[middle, b]) {
            b = middle;
        } else {
            a = middle;
        }
        // Next to a pole the values grow the nearer they are.
        if apart(&[a, b]) <= 0.4 * height || apart(&[a, b]) > 2.0 * height {
            return Ok(None);
        }
    }
}

/// A jump of `f` that no piece's values tell, as it is between the last place of one and the
/// first of the next, or next to an end: the index of the piece after it, and the places
/// around it. Those that change the integral by no more than `least` don't count.
fn unseen_jump<E>(
    f: &mut impl FnMut(f64) -> Result<Complex64, E>,
    pieces: &mut [Piece],
    (from, to): (f64, f64),
    least: f64,
) -> Result<Option<(usize, [f64; 2])>, E> {
    for i in 0..=pieces.len() {
        if pieces.get(i).is_some_and(|p| p.joined) {
            continue;
        }
        let before = i.checked_sub(1).map(|i| pieces[i].ends[1]);
        let after = pieces.get(i).map(|p| p.ends[0]);
        if let Some(piece) = pieces.get_mut(i) {
            piece.joined = true;
        }
        let mut near = |end: f64, (node, _): (f64, Complex64)| {
            // Rounded to the end, it is as near as numbers get: nothing is between.
            let x = Some(end + (node - end) * NEAR_END).filter(|x| *x != end);
            x.map(|x| Ok((x, f(x)?))).transpose()
        };
        let first = match (before, after) {
            (None, Some(after)) => near(from, after)?,
            _ => before,
        };
        let second = match (before, after) {
            (Some(before), None) => near(to, before)?,
            _ => after,
        };
        let (Some(before), Some(after)) = (first, second) else {
            continue;
        };
        let places = [before, after];
        let matters = apart(&places) * (places[1].0 - places[0].0).abs() > least;
        if matters && let Some(cut) = jump(f, places)? {
            return Ok(Some((i, cut)));
        }
    }
    Ok(None)
}

/// The integral of `f` from `from` to `to`; `None` if it doesn't get exact: where it has no
/// finite value, or `f` varies too much. `f` isn't asked for its values at the ends.
pub fn integral<E>(
    mut f: impl FnMut(f64) -> Result<Complex64, E>,
    from: f64,
    to: f64,
) -> Result<Option<Complex64>, E> {
    if from == to {
        return Ok(Some(Complex64::new(0.0, 0.0)));
    }
    let cut = |i: usize| match i {
        0 => from,
        PIECES => to,
        i => {
            let part = i as f64 / PIECES as f64;
            from * (1.0 - part) + to * part
        }
    };
    let span = (to / 2.0 - from / 2.0).abs();
    let mut pieces = Vec::with_capacity(PIECES);
    for i in 0..PIECES {
        pieces.push(piece(&mut f, cut(i), cut(i + 1))?);
    }
    loop {
        let value: Complex64 = pieces.iter().map(|p| p.value).sum();
        let error: f64 = pieces.iter().map(|p| p.error).sum();
        let magnitude: f64 = pieces.iter().map(|p| p.magnitude).sum();
        if !(value.is_finite() && magnitude.is_finite()) {
            return Ok(None);
        }
        // What is no larger than it may be wrong is 0: all cancels.
        let zero = Complex64::new(0.0, 0.0);
        let found = if value.norm() <= error.max(CANCELED * magnitude) {
            zero
        } else {
            value
        };
        let exact = (CANCELED * magnitude).max(EXACT * value.norm());
        // The piece that is the most wrong is halved, unless it is so narrow that its nodes would
        // be rounded to its ends. An integral still wrong there, next to a pole, is infinite.
        let splits = |p: &Piece| {
            let rounded = 1000.0 * f64::EPSILON * p.from.abs().max(p.to.abs());
            (p.to - p.from).abs() > rounded.max(NARROWEST * span)
        };
        let worst = (0..pieces.len())
            .max_by(|&a, &b| pieces[a].error.total_cmp(&pieces[b].error))
            .unwrap_or(0);
        let enough = error <= (CANCELED_ENOUGH * magnitude).max(ENOUGH * value.norm());
        let stuck = !splits(&pieces[worst]);
        if error <= exact || enough && stuck {
            let unseen = unseen_jump(&mut f, &mut pieces, (from, to), 0.1 * exact)?;
            let Some((i, [end, start])) = unseen else {
                return Ok(Some(found));
            };
            let old = i.saturating_sub(1)..(i + 1).min(pieces.len());
            let begins = if i == 0 { from } else { pieces[i - 1].from };
            let ends = pieces.get(i).map_or(to, |p| p.to);
            let mut new = [piece(&mut f, begins, end)?, piece(&mut f, start, ends)?];
            new[0].joined = true;
            new[1].joined = true;
            pieces.splice(old, new);
            continue;
        }
        let worst = (0..pieces.len())
            .filter(|&i| splits(&pieces[i]) && pieces[i].error > 0.0)
            .max_by(|&a, &b| pieces[a].error.total_cmp(&pieces[b].error))
            .filter(|_| pieces.len() < MOST_PIECES);
        let Some(worst) = worst else {
            return Ok(enough.then_some(found));
        };
        let Piece {
            from,
            to,
            steepest,
            halvings,
            joined,
            ..
        } = pieces[worst];
        // Halving comes near a jump only slowly: it is looked for now and then, and the integral
        // cut there.
        let cut = match halvings % 4 {
            2 => jump(&mut f, steepest)?,
            _ => None,
        };
        let found_jump = cut.is_some();
        let middle = from / 2.0 + to / 2.0;
        let [end, start] = cut.unwrap_or([middle, middle]);
        let mut halves = [piece(&mut f, from, end)?, piece(&mut f, start, to)?];
        for half in &mut halves {
            half.halvings = if found_jump { 0 } else { halvings + 1 };
        }
        halves[0].joined = joined;
        halves[1].joined = found_jump;
        pieces.splice(worst..=worst, halves);
    }
}

/// How many columns the extrapolation of a derivative has.
const COLUMNS: usize = 6;

/// The derivative of `f` at `x`, of an `order` from 1; `None` if it has none there, or none
/// that the values around `x` settle on.
///
/// Central differences over ever larger steps, each twice the one before, extrapolated to a
/// step of 0 (Richardson). Small steps suffer from rounding, large ones from what `f` does
/// further away; the most exact in between counts. The steps begin at the smallest, as nothing
/// says how far `f` goes on as it is at `x`.
pub fn derivative<E>(
    mut f: impl FnMut(f64) -> Result<Complex64, E>,
    x: f64,
    order: u32,
) -> Result<Option<Complex64>, E> {
    let here = f(x)?;
    // Powers of two, so that `x + h` is hardly rounded.
    let scale = |x: f64| x.abs().log2().floor() as i32;
    let (first, last) = if x == 0.0 {
        (-100, 60)
    } else {
        // Nearer, a case such as `x < 1` holds on both sides, as comparisons ignore rounding.
        (scale(x) - 36, scale(x).max(0) + 40)
    };
    let mut before: Vec<Complex64> = Vec::new();
    // The best value yet, how wrong it is, and the magnitude of `f` around it over its step's
    // power: what a difference is relative to.
    let mut best: Option<(Complex64, f64, f64)> = None;
    // How far the derivatives right and left of `x` are apart, and how much of it may be rounding.
    let mut corners: Vec<(f64, f64)> = Vec::new();
    // The magnitudes of the differences over their steps, not extrapolated.
    let mut firsts: Vec<f64> = Vec::new();
    for exponent in first..=last {
        let h = 2f64.powi(exponent);
        let around = difference(&mut f, x, h, order, f64::from(order) / 2.0);
        let (difference, mut magnitude) = match around {
            Ok(found) => found,
            // Too far away: what is known from nearer counts.
            Err(_) if best.is_some() => break,
            Err(error) => return Err(error),
        };
        magnitude = magnitude.max(here.norm());
        let power = h.powi(order as i32);
        if !difference.is_finite() || power == 0.0 {
            break;
        }
        if let (Ok((right, a)), Ok((left, b))) = (
            self::difference(&mut f, x, h / 2.0, order, 0.0),
            self::difference(&mut f, x, h / 2.0, order, f64::from(order)),
        ) {
            corners.push((
                (right - left).norm() / power,
                16.0 * f64::EPSILON * a.max(b) / power,
            ));
        }
        firsts.push((difference / power).norm());
        let mut row = vec![difference / power];
        let rounding = f64::EPSILON * magnitude * 2f64.powi(order as i32) / power;
        // One value alone says nothing about how wrong it is.
        for (column, &smaller) in before.iter().enumerate().take(COLUMNS) {
            let factor = 4f64.powi(column as i32 + 1);
            let extrapolated = (smaller * factor - row[column]) / (factor - 1.0);
            let error = (extrapolated - smaller)
                .norm()
                .max((extrapolated - row[column]).norm())
                + rounding;
            if best.is_none_or(|(_, least, _)| error < least) {
                best = Some((extrapolated, error, magnitude / power));
            }
            row.push(extrapolated);
        }
        // Once the values differ far more than they did, larger steps tell of other places.
        let now = before.first().map(|smaller| (row[0] - smaller).norm());
        if let (Some(now), Some((value, error, _))) = (now, best)
            && before.len() > COLUMNS
            && (error <= 1e-14 * value.norm() || now > 1e4 * error)
        {
            break;
        }
        before = row;
    }
    if is_corner(&corners) {
        return Ok(None);
    }
    let settled =
        best.filter(|(value, error, relative)| *error <= 1e-6 * value.norm().max(1e-3 * relative));
    // Values that only shrink with the step, as those of `{0 if x < 0; x^2 otherwise}` at 0.
    let shrinks = firsts.len() > 10 && firsts[..10].windows(2).all(|w| w[0] <= 0.8 * w[1]);
    Ok(match settled {
        Some((value, ..)) => Some(value),
        None => shrinks.then_some(Complex64::new(0.0, 0.0)),
    })
}

/// The difference of an `order` of the values of `f` in steps of `h` around `x`, `before` of them
/// before it, and the largest magnitude of the values.
fn difference<E>(
    f: &mut impl FnMut(f64) -> Result<Complex64, E>,
    x: f64,
    h: f64,
    order: u32,
    before: f64,
) -> Result<(Complex64, f64), E> {
    let mut sum = Complex64::new(0.0, 0.0);
    let mut magnitude: f64 = 0.0;
    // The binomial coefficients, of alternating signs.
    let mut factor = if order.is_multiple_of(2) { 1.0 } else { -1.0 };
    for i in 0..=order {
        let value = f(x + (f64::from(i) - before) * h)?;
        sum += value * factor;
        magnitude = magnitude.max(value.norm());
        factor *= -f64::from(order - i) / f64::from(i + 1);
    }
    Ok((sum, magnitude))
}

/// Whether the derivatives on both sides of a place stay apart however near they are taken, as
/// those of `abs(x)` at 0 do. `corners` has their differences, and how much of each may be
/// rounding, from the nearest, each twice as far as the one before.
fn is_corner(corners: &[(f64, f64)]) -> bool {
    const APART: usize = 3;
    let clear = corners.iter().position(|(d, noise)| *d > 100.0 * noise);
    let Some(at) = clear else {
        return false;
    };
    let same = |a: usize, b: usize| {
        let (a, b) = (corners.get(a), corners.get(b));
        matches!((a, b), (Some((a, _)), Some((b, _))) if (0.5..2.0).contains(&(b / a)))
    };
    same(at, at + APART) && same(at + APART, at + 2 * APART)
}

/// How many steps a root is looked for in.
const STEPS: usize = 400;

/// Where the real function `f` is 0 between `from` and `to`: the first place from `from` on, as
/// far as a look at many places between them tells. `None` if it crosses 0 nowhere. `f` gives
/// `None` where it has no real value; there is no root there.
pub fn root<E>(
    mut f: impl FnMut(f64) -> Result<Option<f64>, E>,
    from: f64,
    to: f64,
) -> Result<Option<f64>, E> {
    let mut before: Option<(f64, f64)> = None;
    for step in 0..=STEPS {
        let part = step as f64 / STEPS as f64;
        let x = if step == STEPS {
            to
        } else {
            from * (1.0 - part) + to * part
        };
        let here = f(x)?.map(|y| (x, y));
        match (before, here) {
            (_, Some((x, 0.0))) => return Ok(Some(x)),
            (Some(a), Some(b)) if (a.1 < 0.0) != (b.1 < 0.0) => {
                if let Some(x) = between(&mut f, a, b)? {
                    return Ok(Some(x));
                }
            }
            _ => {}
        }
        before = here;
    }
    Ok(None)
}

/// The root between the places `a` and `b`, where the function has values of different signs
/// (Brent's method); `None` if it only jumps from one sign to the other there, as at a pole.
fn between<E>(
    f: &mut impl FnMut(f64) -> Result<Option<f64>, E>,
    a: (f64, f64),
    b: (f64, f64),
) -> Result<Option<f64>, E> {
    let largest = a.1.abs().max(b.1.abs());
    let (ends, span) = ([a.0, b.0], (b.0 - a.0).abs());
    let (mut a, mut b) = (a, b);
    // `b` is the best place yet, and the root lies between it and `c`.
    let mut c = a;
    let mut step = b.0 - a.0;
    let mut last = step;
    for _ in 0..200 {
        if (b.1 < 0.0) == (c.1 < 0.0) {
            c = a;
            step = b.0 - a.0;
            last = step;
        }
        if c.1.abs() < b.1.abs() {
            (a, b, c) = (b, c, b);
        }
        let tolerance = 2.0 * f64::EPSILON * b.0.abs() + 1e-18 * span;
        let half = c.0 / 2.0 - b.0 / 2.0;
        if half.abs() <= tolerance || b.1 == 0.0 {
            break;
        }
        if last.abs() >= tolerance && a.1.abs() > b.1.abs() {
            // The secant through two places, or a parabola through three.
            let s = b.1 / a.1;
            let (mut p, mut q) = if a.0 == c.0 {
                (2.0 * half * s, 1.0 - s)
            } else {
                let (q, r) = (a.1 / c.1, b.1 / c.1);
                (
                    s * (2.0 * half * q * (q - r) - (b.0 - a.0) * (r - 1.0)),
                    (q - 1.0) * (r - 1.0) * (s - 1.0),
                )
            };
            if p > 0.0 {
                q = -q;
            }
            p = p.abs();
            if 2.0 * p < (3.0 * half * q - (tolerance * q).abs()).min((last * q).abs()) {
                last = step;
                step = p / q;
            } else {
                step = half;
                last = half;
            }
        } else {
            step = half;
            last = half;
        }
        a = b;
        let x = if step.abs() > tolerance {
            b.0 + step
        } else {
            b.0 + tolerance.copysign(half)
        };
        let Some(y) = f(x)? else {
            return Ok(None);
        };
        b = (x, y);
    }
    // Rounding keeps the place from being exactly 0.
    let (least, most) = (ends[0].min(ends[1]), ends[0].max(ends[1]));
    if b.0 != 0.0
        && b.0.abs() <= 1e-14 * span
        && least <= 0.0
        && 0.0 <= most
        && f(0.0)?.is_some_and(|y| y.abs() <= b.1.abs())
    {
        return Ok(Some(0.0));
    }
    Ok((b.1.abs() <= 1e-6 * largest).then_some(b.0))
}
