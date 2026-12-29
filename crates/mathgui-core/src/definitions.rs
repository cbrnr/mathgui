//! Which definition a name in a formula stands for, to show where a value comes from.

use std::ops::Range;

use crate::ast::{Expr, Statement};
use crate::builtins;
use crate::parse::{parse, parse_placed};
use crate::worksheet::{Content, Worksheet};

/// A name in a formula that stands for a definition above it, if there is one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Use {
    pub name: String,
    /// The bytes of the formula's text it is at.
    pub place: Range<usize>,
}

/// The names in formula `text` that a definition is looked up for, in no particular order: not
/// what is predefined, nor the parameters of the function defined, nor what a loop, a sum, or an
/// integral goes over. None if it doesn't parse.
pub fn uses(text: &str) -> Vec<Use> {
    let mut found = Vec::new();
    if let Ok(placed) = parse_placed(text) {
        let (mut expr, own) = match placed.statement {
            Statement::Define { params, body, .. } => (body, params),
            Statement::Evaluate(expr, _) | Statement::Expr(expr) => (expr, Vec::new()),
        };
        find(&mut expr, &(0..0), &own, &mut found);
    }
    found
}

/// Adds the names of `expr`, which is at `place`, to `found`, but for the `own` ones of what it
/// is in.
fn find(expr: &mut Expr, place: &Range<usize>, own: &[String], found: &mut Vec<Use>) {
    match expr {
        Expr::Placed(place, inner) => return find(inner, place, own, found),
        // A call's place is that of the function's name.
        Expr::Name(name) | Expr::Call(name, _) | Expr::CallEach(name, _)
            if !own.contains(name) && !builtins::reserved(name) =>
        {
            found.push(Use {
                name: name.clone(),
                place: place.clone(),
            });
        }
        _ => {}
    }
    // What a variable goes through doesn't know it.
    let (of, through, names) = match expr {
        Expr::Loops(element, loops) => {
            let names = loops.iter().map(|each| each.name.clone()).collect();
            let through = loops.iter_mut().map(|each| &mut each.values).collect();
            (element, through, names)
        }
        Expr::Big(_, term, each) => (term, vec![&mut each.values], vec![each.name.clone()]),
        Expr::Over(_, of, span) => {
            let name = span.name.clone();
            (of, vec![&mut span.from, &mut span.to], vec![name])
        }
        expr => {
            expr.each_inner(&mut |inner| find(inner, place, own, found));
            return;
        }
    };
    for values in through {
        find(values, place, own, found);
    }
    let own: Vec<String> = own.iter().cloned().chain(names).collect();
    find(of, place, &own, found);
}

/// The region of `worksheet` that defines what `name` stands for in region `index`: the last
/// one before it that defines it.
pub fn definition(worksheet: &Worksheet, index: usize, name: &str) -> Option<usize> {
    let order = worksheet.order();
    let before = order.iter().rev().skip_while(|&&region| region != index);
    before.skip(1).copied().find(|&region| {
        let Content::Math(text) = &worksheet.regions[region].content else {
            return false;
        };
        text.contains(":=")
            && matches!(parse(text), Ok(Statement::Define { name: defined, .. }) if defined == name)
    })
}
