//! What a step is called in the list of them, such as "Move R1" or "Delete 3 tracks".

use ecad_model::Board;

use crate::change::Change;
use crate::command::{Laying, PLACE_NAMES, UPDATE};
use crate::item::Item;

/// The step of filling areas because someone asked for it.
pub(crate) const REFILL: &str = "Refill areas";

/// What fills areas goes by its name alone, as nobody has to know which of them have got other copper.
///
/// `name` is that of the command, and the change led from the first board to the second.
pub(crate) fn label(name: &str, change: &Change, old: &Board, new: &Board) -> String {
    // Such a step is known by what was done, and not by all the pieces that came and went.
    if name == UPDATE || name == PLACE_NAMES || Laying::is_name(name) {
        return name.to_owned();
    }
    let gone: Vec<Item> = change.changed.iter().chain(&change.removed).copied().collect();
    let (items, board) = if gone.is_empty() {
        (&change.added, new)
    } else {
        (&gone, old)
    };
    if name == REFILL {
        return name.to_owned();
    }
    let name = if name == "Change properties" { "Change" } else { name };
    let what = match items[..] {
        [] => return name.to_owned(),
        [Item::Footprint(n)] if !board.footprints[n as usize].reference().is_empty() => {
            board.footprints[n as usize].reference().to_owned()
        }
        [item] => kind(item).to_owned(),
        [first, ..] if items.iter().all(|&i| kind(i) == kind(first)) => format!("{} {}s", items.len(), kind(first)),
        _ => format!("{} things", items.len()),
    };
    format!("{name} {what}")
}

fn kind(item: Item) -> &'static str {
    match item {
        Item::Track(_) => "track",
        Item::Via(_) => "via",
        Item::Zone(_) => "copper area",
        Item::Footprint(_) => "part",
        Item::Shape(_) => "drawing",
        Item::Text(_) | Item::Property(..) => "text",
    }
}
