//! Microvias that stand on each other more often than the board allows. KiCad has no such check.
//!
//! Two microvias stand on each other when one ends on the layer where the other starts and their holes overlap seen
//! from above. Holes that do not overlap are staggered.

use ecad_model::{LayerId, Rect, Via, ViaKind};
use ecad_rules::{Answer, Item, ItemId, Reason};

use super::{Check, Finding, Kind, Limit, Scene, item_of, items, never_near};

pub(super) const MICROVIA_STACKS: Check = Check {
    kinds: &[Kind::StackedMicrovias],
    subjects: |scene| {
        if scene.rules.stacked_microvias().is_none() {
            return Vec::new();
        }
        items(
            scene,
            |_, item| matches!(item, Item::Via(v) if v.kind == ViaKind::Micro),
        )
    },
    reach: never_near,
    run: |scene, subject, out| {
        let (Some((id, Item::Via(via))), Some(most)) = (item_of(scene, subject), scene.rules.stacked_microvias())
        else {
            return;
        };
        let stack = stack_of(scene, id, via);
        let high = height(&stack);
        // The first of the stack in the board's lists speaks for all of it.
        if high <= usize::from(most) || stack.iter().any(|(other, _)| *other < id) {
            return;
        }
        let mut items: Vec<(ItemId, LayerId)> = stack.iter().map(|(id, via)| (*id, via.span.0)).collect();
        items.sort_by_key(|(_, upper)| *upper);
        let asked = Answer {
            reason: Reason::Board,
            ..Answer::default()
        };
        let note = format!("{high} stand on each other, and at most {most} may");
        let finding = Finding::new(
            Kind::StackedMicrovias,
            items.into_iter().map(|(id, _)| id).collect::<Vec<_>>(),
            via.at,
        );
        out.push(
            finding
                .because(&asked)
                .measured(Limit::AtMost(most.into()), high as f64)
                .noting(note),
        );
    },
};

/// Every microvia that stands on this one, or on one that does, and so on.
fn stack_of<'a>(scene: &Scene<'a>, id: ItemId, via: &'a Via) -> Vec<(ItemId, &'a Via)> {
    let mut stack = vec![(id, via)];
    let mut next = 0;
    while let Some(&(_, low)) = stack.get(next) {
        let near: Vec<ItemId> = scene
            .holes
            .near(&Rect::around([low.at]), low.drill)
            .map(|e| e.id)
            .collect();
        for other in near {
            let Some(Item::Via(high)) = scene.item(other) else {
                continue;
            };
            let is_new = !stack.iter().any(|(known, _)| *known == other);
            if is_new && high.kind == ViaKind::Micro && stands_on(low, high) {
                stack.push((other, high));
            }
        }
        next += 1;
    }
    stack
}

/// Whether two microvias meet on a layer and their holes overlap seen from above.
fn stands_on(a: &Via, b: &Via) -> bool {
    let meet = a.span.1 == b.span.0 || b.span.1 == a.span.0;
    meet && a.at.distance(b.at) < (a.drill + b.drill) as f64 / 2.0
}

/// How many stand on each other: as many as there are spans among them, as two of one span never stand on each other.
fn height(stack: &[(ItemId, &Via)]) -> usize {
    let mut spans: Vec<(LayerId, LayerId)> = stack.iter().map(|(_, via)| via.span).collect();
    spans.sort_unstable();
    spans.dedup();
    spans.len()
}
