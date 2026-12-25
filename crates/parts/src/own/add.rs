//! Putting a part in the user's own library.

use std::fs;
use std::path::{Path, PathBuf};

use ecad_kicad::{Error, Node, SYMBOLS_VERSION, Tree, library_symbol_text, load_footprint, quote, save};

use super::OwnLibrary;
use crate::import::with_files;
use crate::{NewFootprint, NewPart, SuppliedModel, plain_layers};

/// Why a part is not in the library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotAdded {
    /// Something else in it has the same name, and nobody said that it may go. Names what, such as `the symbol LM358`.
    Taken(Vec<String>),
    /// In words for the user.
    Failed(String),
}

impl OwnLibrary {
    /// Adds a part. What has the same name in the library is only replaced if `replaces` says so.
    pub fn add(&self, part: &NewPart, replaces: bool) -> Result<(), NotAdded> {
        let failed = |why: Error| NotAdded::Failed(format!("The part could not be added: {why}"));
        let mut symbols = self.symbols_file().map_err(failed)?;
        let taken = self.taken(part, &symbols);
        if !taken.is_empty() && !replaces {
            return Err(NotAdded::Taken(taken));
        }
        put_symbol(&mut symbols, part).map_err(failed)?;
        // The symbol comes last, so that it never names a footprint that is not there.
        if let Some(footprint) = &part.footprint {
            self.put_footprint(footprint).map_err(failed)?;
        }
        make_folder_of(&self.symbols).map_err(failed)?;
        save(&symbols, &self.symbols).map_err(failed)?;
        Ok(())
    }

    /// The file of the symbols, or an empty one when there is none yet.
    fn symbols_file(&self) -> Result<Tree, Error> {
        if !self.symbols.exists() {
            let empty = format!("(kicad_symbol_lib\n\t(version {SYMBOLS_VERSION})\n\t(generator \"ecad\")\n)\n");
            return Tree::parse(empty.into_bytes());
        }
        let tree = Tree::read(&self.symbols)?;
        if tree.root().head() != b"kicad_symbol_lib" || !tree.repairs().is_empty() {
            return Err(Error::Edit("the file of your own symbols is damaged"));
        }
        Ok(tree)
    }

    /// What the part would replace.
    fn taken(&self, part: &NewPart, symbols: &Tree) -> Vec<String> {
        let mut all = vec![];
        let name = name_of(part);
        if symbols
            .root()
            .all("symbol")
            .any(|symbol| symbol.arg(0).is_some_and(|word| word.text() == name))
        {
            all.push(format!("the symbol {name}"));
        }
        let Some(footprint) = &part.footprint else { return all };
        let is_other = |file: &Path, data: &[u8]| file.exists() && fs::read(file).ok().as_deref() != Some(data);
        let text = with_files(&footprint.text, &footprint.models, &self.models);
        if is_other(&self.footprint_file(footprint), text.as_bytes()) {
            all.push(format!("the footprint {}", footprint.name));
        }
        let models = footprint.models.iter();
        let others = models.filter(|model| is_other(&self.models.join(&model.name), &model.data));
        all.extend(others.map(|model| format!("the 3D model {}", model.name)));
        all
    }

    fn footprint_file(&self, footprint: &NewFootprint) -> PathBuf {
        self.footprints.join(format!("{}.kicad_mod", footprint.name))
    }

    fn put_footprint(&self, footprint: &NewFootprint) -> Result<(), Error> {
        for model in &footprint.models {
            self.put_model(model)?;
        }
        let file = self.footprint_file(footprint);
        make_folder_of(&file)?;
        let text = with_files(&footprint.text, &footprint.models, &self.models);
        save(&Tree::parse(text.into_bytes())?, &file)?;
        // It is read again, as a footprint that is not there as it was seen must not go on a board.
        load_footprint(&file, &plain_layers()).map(drop)
    }

    /// Writes the file aside and then renames it, so that there is never half of one.
    fn put_model(&self, model: &SuppliedModel) -> Result<(), Error> {
        let file = self.models.join(&model.name);
        make_folder_of(&file)?;
        let draft = self.models.join(format!("{}.{}.tmp", model.name, std::process::id()));
        let written = fs::write(&draft, &model.data).and_then(|()| fs::rename(&draft, &file));
        written.map_err(|why| {
            let _ = fs::remove_file(&draft);
            Error::File(file, why)
        })
    }
}

fn make_folder_of(file: &Path) -> Result<(), Error> {
    let Some(folder) = file.parent() else { return Ok(()) };
    fs::create_dir_all(folder).map_err(|why| Error::File(folder.to_owned(), why))
}

/// The name of its symbol without that of the library.
fn name_of(part: &NewPart) -> &str {
    part.symbol
        .id
        .split_once(':')
        .map_or(&*part.symbol.id, |(_, name)| name)
}

/// Puts the symbol in, in place of one with its name, and has it ask for the part's footprint.
fn put_symbol(symbols: &mut Tree, part: &NewPart) -> Result<(), Error> {
    let name = name_of(part);
    let text = library_symbol_text(&part.symbol, name, symbols.version())?;
    let text = match &part.footprint {
        Some(footprint) => with_footprint(text, &format!("{}:{}", OwnLibrary::NAME, footprint.name))?,
        None => text,
    };
    let root = symbols.root();
    let old = root
        .all("symbol")
        .find(|symbol| symbol.arg(0).is_some_and(|word| word.text() == name));
    match old.map(|old| old.id()) {
        Some(old) => symbols.replace(old, &text),
        None => symbols.insert(root.id(), None, &text),
    }
}

fn with_footprint(symbol: String, footprint: &str) -> Result<String, Error> {
    let old = Tree::parse(symbol.into_bytes())?;
    let mut tree = old.clone();
    let root = old.root();
    let is_it = |property: &Node| property.arg(0).is_some_and(|name| name.text() == "Footprint");
    match root.all("property").find(is_it).and_then(|property| property.arg(1)) {
        Some(value) => tree.replace(value.id(), &quote(footprint))?,
        None => {
            let place = root.all("property").last().or_else(|| root.arg(0));
            let hidden = "(at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes))";
            let text = format!("(property \"Footprint\" {} {hidden})", quote(footprint));
            tree.insert(root.id(), place.map(|node| node.id()), &text)?;
        }
    }
    Ok(String::from_utf8_lossy(&tree.to_bytes()).into_owned())
}
