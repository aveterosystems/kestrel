//! The words of the version a file is in.
//!
//! When each came is told by KiCad's `eeschema/sch_file_versions.h`. Copyright (C) 2020 CERN. Copyright The
//! KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use crate::Tree;

/// Writes what depends on the version of the file.
#[derive(Clone, Copy)]
pub(super) struct Words {
    pub version: u32,
}

impl Words {
    pub fn of(tree: &Tree) -> Self {
        Self {
            version: tree.version(),
        }
    }

    /// The words of a symbol library, whose versions are dated apart from those of sheets. The last library version
    /// of KiCad 10 came a few days before that of its sheets, with the same words.
    pub fn of_library(tree: &Tree) -> Self {
        let version = tree.version();
        Self {
            version: if version >= 20251024 {
                version.max(20251028)
            } else {
                version
            },
        }
    }

    /// Whether what a symbol is called in each place stands with the symbol, and not in the top sheet.
    pub fn has_instances(self) -> bool {
        self.version >= 20221002
    }

    /// Whether the page numbers of a sheet stand with the sheet, and not in the top sheet.
    pub fn has_pages(self) -> bool {
        self.version >= 20221110
    }

    /// What says that a field is hidden stands in it from KiCad 10 on, and before among how it is drawn.
    pub fn hides_in_field(self) -> bool {
        self.version >= 20251028
    }

    pub fn hide(self) -> &'static str {
        if self.version >= 20231120 { "(hide yes)" } else { "hide" }
    }

    /// A setting that is on or off. A version that does not know it has it only where it is not as usual, since
    /// KiCad reads it whatever the version says.
    pub fn flag(self, name: &str, on: bool) -> String {
        let since = match name {
            "exclude_from_sim" => 20230409,
            "dnp" => 20220914,
            "show_name" | "do_not_autoplace" | "in_pos_files" => 20251028,
            _ => 0,
        };
        let word = if on { "yes" } else { "no" };
        let usual = name == "in_pos_files";
        if self.version >= since || on != usual {
            format!(" ({name} {word})")
        } else {
            String::new()
        }
    }

    /// Flags in fonts, which older files have as a word alone.
    pub fn font_flag(self, name: &str) -> String {
        if self.version >= 20231120 {
            format!("({name} yes)")
        } else {
            name.into()
        }
    }

    pub fn body(self) -> &'static str {
        if self.version >= 20250827 {
            "body_style"
        } else {
            "convert"
        }
    }

    pub fn uuid(self, uuid: &str) -> String {
        if self.version >= 20231120 {
            format!("(uuid \"{uuid}\")")
        } else {
            format!("(uuid {uuid})")
        }
    }

    /// A text as this version has it: nothing at all was written as `~`, and overbars as `~NAME~`.
    pub fn value(self, text: &str) -> String {
        if text.is_empty() && self.version < 20250318 {
            return "~".into();
        }
        if self.version >= 20210606 {
            return text.into();
        }
        let mut out = String::new();
        let mut rest = text;
        while let Some((before, (name, after))) = rest.split_once("~{").and_then(|(b, r)| Some((b, r.split_once('}')?)))
        {
            out += &format!("{before}~{name}~");
            rest = after;
        }
        out + rest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_as_the_version_has_them() {
        let old = Words { version: 20210406 };
        assert_eq!(old.value("a~{RESET}/~{B}c"), "a~RESET~/~B~c");
        assert_eq!(old.value("~{open"), "~{open");
        assert_eq!(old.value(""), "~");
        let new = Words { version: 20260306 };
        assert_eq!((new.value(""), new.value("~{B}")), ("".into(), "~{B}".into()));
    }
}
