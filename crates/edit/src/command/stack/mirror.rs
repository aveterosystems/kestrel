//! Which sheets lie opposite each other, seen from the middle of the board.

use ecad_model::{StackKind, StackLayer};

/// The sheet as far from the bottom as this one is from the top. `None` in the middle, and where another kind of
/// sheet lies there, as nothing said of the one then fits the other.
pub fn opposite(stack: &[StackLayer], sheet: usize) -> Option<usize> {
    let other = stack.len().checked_sub(sheet + 1)?;
    (other != sheet && group(&stack[sheet]) == group(&stack[other])).then_some(other)
}

/// Whether the board is the same from the top down as from the bottom up, in all that makes it bow in the oven.
pub fn is_symmetric(stack: &[StackLayer]) -> bool {
    stack.iter().zip(stack.iter().rev()).all(|(a, b)| {
        let kind = |s: &StackLayer| match s.kind {
            StackKind::Copper(_) => 0,
            StackKind::Core => 1,
            StackKind::Prepreg => 2,
            StackKind::Finish => 3,
        };
        (kind(a), a.thickness, &a.material) == (kind(b), b.thickness, &b.material)
    })
}

/// Copper, insulation, or what is on the outside. Core and prepreg can take each other's place.
fn group(sheet: &StackLayer) -> u8 {
    match sheet.kind {
        StackKind::Copper(_) => 0,
        StackKind::Core | StackKind::Prepreg => 1,
        StackKind::Finish => 2,
    }
}
