//! The layer stack, what each copper layer is for, and how thick the board is.

use ecad_model::*;

use super::{UNSAVED, Writer};
use crate::{Error, Node, Tree, length, number, quote};

/// One sheet of the stack in the file, which may be one of several in a layer of insulation.
struct Sheet<'a> {
    layer: Node<'a>,
    /// What stands before its words.
    first: Node<'a>,
    words: Vec<Node<'a>>,
}

impl Writer<'_> {
    pub fn stack(&self, tree: &mut Tree) -> Result<(), Error> {
        let (old, new) = (self.old, self.new);
        if old.layers != new.layers {
            self.uses(tree)?;
        }
        if old.stackup != new.stackup {
            if old.stackup.is_empty() {
                self.new_stack(tree)?;
            } else {
                self.sheets(tree)?;
            }
        }
        if old.thickness != new.thickness {
            self.thickness(tree)?;
        }
        Ok(())
    }

    fn thickness(&self, tree: &mut Tree) -> Result<(), Error> {
        let (root, thickness) = (self.tree.root(), length(self.new.thickness));
        let list = format!("(thickness {thickness})");
        let Some(general) = root.get("general") else {
            let first = root
                .args()
                .filter(|n| matches!(n.head(), b"version" | b"generator" | b"generator_version"));
            return tree.insert(root.id(), first.last().map(Node::id), &format!("(general {list})"));
        };
        match general.get("thickness").and_then(|t| t.arg(0)) {
            Some(word) => tree.replace(word.id(), &thickness),
            None => tree.insert(general.id(), general.children().next().map(Node::id), &list),
        }
    }

    /// The word in the table of layers that says what a copper layer is for.
    fn uses(&self, tree: &mut Tree) -> Result<(), Error> {
        let (old, new) = (&self.old.layers, &self.new.layers);
        let table = self.tree.root().get("layers").ok_or(UNSAVED)?;
        for (old, new) in old.iter().zip(&**new).filter(|(old, new)| old != new) {
            let known = Layer {
                kind: new.kind,
                ..old.clone()
            };
            let LayerKind::Copper(to) = new.kind else {
                return Err(UNSAVED);
            };
            // Before KiCad 6 the table has the user's name for a layer.
            let is_it = |line: &Node| {
                let name = line.args().next().map(|name| name.text());
                name.is_some_and(|name| *name == *old.name || Some(&*name) == old.title.as_deref())
            };
            let word = table.args().find(is_it).and_then(|line| line.arg(1)).ok_or(UNSAVED)?;
            if known != *new {
                return Err(UNSAVED);
            }
            let to = match to {
                CopperUse::Signal => "signal",
                CopperUse::Power => "power",
                CopperUse::Mixed => "mixed",
                CopperUse::Jumper => "jumper",
            };
            tree.replace(word.id(), to)?;
        }
        Ok(())
    }

    fn sheets(&self, tree: &mut Tree) -> Result<(), Error> {
        let stack = self.tree.root().get("setup").and_then(|s| s.get("stackup"));
        let sheets = sheets_of(stack.ok_or(UNSAVED)?);
        let (old, new) = (&self.old.stackup, &self.new.stackup);
        if sheets.len() < old.len() || old.len() != new.len() {
            return Err(UNSAVED);
        }
        for ((sheet, old), new) in sheets.iter().zip(&**old).zip(&**new).filter(|((_, a), b)| a != b) {
            change_sheet(tree, sheet, old, new)?;
        }
        Ok(())
    }

    fn new_stack(&self, tree: &mut Tree) -> Result<(), Error> {
        let sheets: Vec<String> = self.new.stackup.iter().map(|s| self.sheet_text(s)).collect();
        let stack = format!("(stackup {})", sheets.join(" "));
        let root = self.tree.root();
        match root.get("setup") {
            Some(setup) => tree.insert(setup.id(), setup.children().next().map(Node::id), &stack),
            None => {
                let after = root.get("layers").ok_or(UNSAVED)?;
                tree.insert(root.id(), Some(after.id()), &format!("(setup {stack})"))
            }
        }
    }

    /// A sheet as KiCad writes it.
    fn sheet_text(&self, sheet: &StackLayer) -> String {
        let named = self.new.layers.iter().find(|l| l.name == sheet.name);
        let kind = match (sheet.kind, named) {
            (StackKind::Copper(_), _) => "copper".to_owned(),
            (StackKind::Core, _) => "core".to_owned(),
            (StackKind::Prepreg, _) => "prepreg".to_owned(),
            (StackKind::Finish, layer) => {
                let side = if layer.is_some_and(|l| l.side == Side::Bottom) {
                    "Bottom"
                } else {
                    "Top"
                };
                let what = match layer.map(|l| l.kind) {
                    Some(LayerKind::Silk) => "Silk Screen",
                    Some(LayerKind::Paste) => "Solder Paste",
                    _ => "Solder Mask",
                };
                format!("{side} {what}")
            }
        };
        let mut text = format!("(layer {} (type {})", quote(&sheet.name), quote(&kind));
        if sheet.thickness > 0 {
            text += &format!(" (thickness {})", length(sheet.thickness));
        }
        for (name, value) in words_of(sheet).into_iter().filter_map(|(n, v)| Some((n, v?))) {
            text += &format!(" ({name} {value})");
        }
        text + ")"
    }
}

/// What a sheet says of its material, in the order KiCad has it.
fn words_of(sheet: &StackLayer) -> [(&'static str, Option<String>); 3] {
    [
        ("material", sheet.material.as_ref().map(|m| quote(m))),
        ("epsilon_r", sheet.permittivity.map(number)),
        ("loss_tangent", sheet.loss_tangent.map(number)),
    ]
}

/// The sheets of a stack, in the order that reading gives them in.
fn sheets_of(stack: Node) -> Vec<Sheet> {
    let mut sheets = Vec::new();
    for layer in stack.all("layer") {
        let Some(name) = layer.args().next() else { continue };
        let mut sheet = Sheet {
            layer,
            first: name,
            words: vec![],
        };
        for word in layer.args().skip(1) {
            if word.word() == b"addsublayer" {
                let next = Sheet {
                    layer,
                    first: word,
                    words: vec![],
                };
                sheets.push(std::mem::replace(&mut sheet, next));
            } else {
                sheet.words.push(word);
            }
        }
        sheets.push(sheet);
    }
    sheets
}

fn change_sheet(tree: &mut Tree, sheet: &Sheet, old: &StackLayer, new: &StackLayer) -> Result<(), Error> {
    let known = StackLayer {
        kind: new.kind,
        thickness: new.thickness,
        material: new.material.clone(),
        permittivity: new.permittivity,
        loss_tangent: new.loss_tangent,
        ..old.clone()
    };
    if known != *new {
        return Err(UNSAVED);
    }
    // Only the first sheet of a layer says what kind they all are.
    if let (true, Some(word)) = (old.kind != new.kind, find(sheet, "type").and_then(|t| t.arg(0))) {
        let kind = if new.kind == StackKind::Prepreg {
            "prepreg"
        } else {
            "core"
        };
        tree.replace(word.id(), &quote(kind))?;
    }
    let mut after = find(sheet, "color").or(find(sheet, "type")).unwrap_or(sheet.first);
    let mut added = Vec::new();
    let thickness = (old.thickness != new.thickness).then(|| length(new.thickness));
    let mut changes = vec![("thickness", thickness)];
    let words = words_of(old).into_iter().zip(words_of(new));
    changes.extend(words.map(|(old, (name, new))| (name, new.filter(|new| Some(new) != old.1.as_ref()))));
    for (name, value) in changes {
        let there = find(sheet, name);
        match (there.and_then(|list| list.arg(0)), value) {
            (Some(word), Some(value)) => tree.replace(word.id(), &value)?,
            (None, Some(value)) => added.push(format!("({name} {value})")),
            _ => {}
        }
        after = there.unwrap_or(after);
    }
    // What is added in one place stands there in the order it was added in.
    for word in added {
        tree.insert(sheet.layer.id(), Some(after.id()), &word)?;
    }
    Ok(())
}

fn find<'a>(sheet: &Sheet<'a>, name: &str) -> Option<Node<'a>> {
    sheet.words.iter().find(|word| word.head() == name.as_bytes()).copied()
}
