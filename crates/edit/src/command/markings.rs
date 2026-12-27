//! Markings, which are the texts that this program writes on the silkscreen by itself.

use std::sync::Arc;

use ecad_model::*;

use super::Error;
use super::add::{New, add};
use super::draft::Draft;
use crate::Item;

/// Takes markings away and adds others.
pub(super) fn change(draft: &mut Draft, remove: &[u32], new: &[(Text, u128)]) -> Result<(), Error> {
    let texts = draft.board.texts.len() as u32;
    if let Some(&none) = remove.iter().find(|&&n| n >= texts) {
        return Err(Error::NoItem(Item::Text(none)));
    }
    draft.remove(remove.iter().copied().map(Item::Text).collect());
    let items: Vec<New> = new.iter().map(|(text, _)| New::Text(text.clone())).collect();
    let numbers = add(draft, &items)?;
    let uuids = new.iter().map(|(_, uuid)| *uuid);
    Arc::make_mut(&mut draft.board.markings).extend(numbers.into_iter().zip(uuids));
    Ok(())
}
