//! What a sheet says about each place it is used in: references and units of symbols, pages of child sheets.

use std::sync::Arc;

use ecad_model::*;

use super::super::fragment::Fragment;
use super::super::variants::rewrite;
use super::UNSAVED;
use super::looks::put;
use super::sheet::SheetWriter;
use crate::values::first_text;
use crate::variants::{In, part_variant_text};
use crate::{Error, Node, quote};

/// What an item is in one use of its sheet: the path of the use, and the lists that go with it.
pub(super) struct Use {
    pub path: Arc<str>,
    pub says: Vec<(&'static str, String)>,
    /// How a symbol differs in each design variant.
    pub variants: Vec<PartVariant>,
}

impl Use {
    pub fn of_symbol(one: &SymbolInstance) -> Self {
        let reference = format!("(reference {})", quote(&one.reference));
        Self {
            path: one.path.clone(),
            says: vec![("reference", reference), ("unit", format!("(unit {})", one.unit))],
            variants: one.variants.clone(),
        }
    }

    pub fn of_page((path, page): &(Arc<str>, Arc<str>)) -> Self {
        Self {
            path: path.clone(),
            says: vec![("page", format!("(page {})", quote(page)))],
            variants: Vec::new(),
        }
    }

    fn text(&self) -> String {
        let says = self.says.iter().map(|(_, text)| format!(" {text}"));
        let varied = self.variants.iter().filter(|v| !v.is_empty());
        let says: String = says
            .chain(varied.map(|v| format!(" {}", part_variant_text(v, In::Schematic))))
            .collect();
        format!("(path {}{says})", quote(&self.path))
    }
}

impl SheetWriter<'_> {
    /// All uses of a new item.
    pub fn uses(&self, uses: &[Use]) -> String {
        let paths: Vec<String> = uses.iter().map(Use::text).collect();
        format!("(instances (project {} {}))", quote(self.project), paths.join(" "))
    }

    /// Changes what the list `node` says about its uses in this project. Those of other projects that share the
    /// sheet stay, except in a copy, which they do not know. `old` are the uses the file was read with.
    pub fn change_uses(
        &self,
        f: &mut Fragment,
        node: Node,
        (old, new): (&[Use], &[Use]),
        is_copy: bool,
    ) -> Result<(), Error> {
        let same = old.len() == new.len()
            && old
                .iter()
                .zip(new)
                .all(|(o, n)| o.path == n.path && o.says == n.says && o.variants == n.variants);
        if same && !is_copy {
            return Ok(());
        }
        let Some(instances) = node.get("instances") else {
            return f.insert(node, &["pin", "property", "uuid"], &self.uses(new));
        };
        let known: Vec<(Node, Node)> = instances
            .all("project")
            .flat_map(|project| project.all("path").map(move |path| (project, path)))
            .collect();
        let find = |path: &str| known.iter().find(|(_, node)| *first_text(*node) == *path);
        for (_, path) in &known {
            let name = first_text(*path);
            let is_ours = new.iter().any(|u| u.path == name);
            if !is_ours && (is_copy || old.iter().any(|u| u.path == name)) {
                f.remove(*path)?;
            }
        }
        let own = instances
            .all("project")
            .find(|p| p.all("path").any(|path| self.is_here(&first_text(path))));
        let own = own.or_else(|| instances.all("project").find(|p| *first_text(*p) == *self.project));
        let mut added = Vec::new();
        for one in new {
            let Some((_, path)) = find(&one.path) else {
                added.push(one.text());
                continue;
            };
            for (name, text) in &one.says {
                put(f, *path, name, &["reference"], Some(text))?;
            }
            if old
                .iter()
                .find(|o| o.path == one.path)
                .is_none_or(|o| o.variants != one.variants)
            {
                rewrite(f, *path, &one.variants, In::Schematic, &[])?;
            }
        }
        match own {
            _ if added.is_empty() => {}
            Some(own) => {
                for text in &added {
                    f.insert(own, &["path"], text)?;
                }
            }
            None => f.insert(
                instances,
                &["project"],
                &format!("(project {} {})", quote(self.project), added.join(" ")),
            )?,
        }
        if is_copy {
            for project in instances
                .all("project")
                .filter(|p| own.is_none_or(|own| own.id() != p.id()))
            {
                f.remove(project)?;
            }
        }
        Ok(())
    }

    /// Whether a path starts at the top sheet of this project.
    fn is_here(&self, path: &str) -> bool {
        let top = self.edited.instances.first().map_or("", |i| &i.path);
        path.strip_prefix(top)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }

    /// The page number of a child sheet in every use of this one, by the path of that use.
    pub fn pages(&self, schematic: &Schematic, sheet: usize, child: &str) -> Vec<(Arc<str>, Arc<str>)> {
        let uses = schematic.instances.iter().enumerate().filter(|(_, i)| i.sheet == sheet);
        let page = |(n, one): (usize, &SheetInstance)| {
            let below = schematic.instances.iter().filter(|i| i.parent == Some(n));
            let mut below = below.filter(|i| i.path.rsplit('/').next() == Some(child));
            Some((one.path.clone(), below.next()?.page.clone()))
        };
        uses.filter_map(page).collect()
    }
}

/// The places in `sheet` that are the drawings of its symbols, without those only made for chosen functions.
pub(super) fn plain(sheet: &Sheet, def: Option<usize>) -> Option<usize> {
    let def = def?;
    Some(sheet.library.get(def)?.plain.unwrap_or(def))
}

/// The drawing of a symbol. `None` when its sheet does not have it.
pub(super) fn drawing_of(sheet: &Sheet, symbol: &Symbol) -> Result<Option<Arc<SymbolDef>>, Error> {
    match symbol.def {
        Some(def) => sheet.library.get(def).cloned().map(Some).ok_or(UNSAVED),
        None => Ok(None),
    }
}
