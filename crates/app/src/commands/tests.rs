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
        for id in items.iter().chain(menu_items(i, true)).filter(|i| !i.is_empty()) {
            assert!(ids.contains(id), "{name} lists {id}, which is not a command");
        }
    }
}
