use std::collections::BTreeSet;

use crate::commands::{
    menus::{MENUS, menu_items},
    *,
};

#[test]
fn every_menu_item_is_a_command_and_no_command_is_listed_twice() {
    let ids: BTreeSet<_> = COMMANDS.iter().map(|c| c.id).collect();
    assert_eq!(ids.len(), COMMANDS.len());
    for (i, (name, items)) in MENUS.iter().enumerate() {
        let others = [Place::Schematic, Place::Footprint, Place::Symbol]
            .map(|place| menu_items(i, place))
            .concat();
        for id in items.iter().chain(&others).filter(|i| !i.is_empty()) {
            assert!(ids.contains(id), "{name} lists {id}, which is not a command");
        }
    }
}
