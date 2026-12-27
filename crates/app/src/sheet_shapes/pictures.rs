//! Pictures on a sheet, such as logos and photographs: taking them from a file or from what was copied, and their size
//! in the properties. A new one follows the pointer until it is put down.

use std::{path::PathBuf, sync::Arc};

use ecad_edit::schematic::{Command, New, Setting, SheetItem};
use ecad_model::{Nm, Picture, PictureFile};
use ecad_nets::Item;
use gpui::{AnyElement, AppContext, ClipboardEntry, Context, PathPromptOptions, Window};

use super::{lengths::Length, section::same};
use crate::{
    widgets::rows::{pairs, row},
    workspace::{View, Workspace},
};

/// The longer side of a new picture is at most this, as photographs can be larger than the sheet.
const LARGEST_AT_FIRST: Nm = 100_000_000;

const FAULT: &str = "Use a PNG or JPEG file.";

/// Whether a file is a picture, by the end of its name.
pub(crate) fn is_picture(path: &std::path::Path) -> bool {
    let end = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    ecad_picture::EXTENSIONS.contains(&&*end)
}

impl Workspace {
    /// Asks for a picture to put on the sheet.
    pub(crate) fn ask_for_picture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Place".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(answer) = asked.await else { return };
            let _ = this.update_in(cx, |this, window, cx| match answer {
                Ok(paths) => {
                    if let Some(path) = paths.and_then(|paths| paths.into_iter().next()) {
                        this.place_picture_of(path, window, cx);
                    }
                }
                Err(why) => this.flash(format!("Couldn't open the file dialogue: {why}"), cx),
            });
        })
        .detach();
    }

    /// Reads a picture and has it follow the pointer over the schematic, whatever is on show now.
    pub(crate) fn place_picture_of(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.design.schematic.instances.is_empty() {
            return self.flash("Open a schematic first, then add a picture to it.", cx);
        }
        self.put_back(cx);
        if self.view != View::Split || self.settings.layout.twin {
            self.set_view(View::Schematic, cx);
        }
        self.on_sheet = true;
        self.panes_focus[0].focus(window, cx);
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.read_picture(name, move || std::fs::read(path), cx);
    }

    /// Has a picture that was copied in another program follow the pointer. False when none was.
    pub(crate) fn paste_picture(&mut self, cx: &mut Context<Self>) -> bool {
        let entries = cx
            .read_from_clipboard()
            .map(|copied| copied.entries)
            .unwrap_or_default();
        let copied = entries.into_iter().find_map(|entry| match entry {
            ClipboardEntry::Image(image) => Some(image.bytes),
            _ => None,
        });
        let Some(bytes) = copied else { return false };
        self.read_picture("the copied picture".into(), move || Ok(bytes), cx);
        true
    }

    fn read_picture(
        &mut self,
        name: String,
        bytes: impl FnOnce() -> std::io::Result<Vec<u8>> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let read = cx.background_spawn(async move {
            let bytes = bytes().map_err(|why| why.to_string())?;
            let file = ecad_picture::read(bytes).map(Arc::new).ok_or(FAULT)?;
            // Its pixels are worked out here, and kept until it is drawn.
            let pixels = ecad_picture::pixels(&file).ok_or(FAULT)?;
            Ok::<_, String>((file, pixels))
        });
        cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |this, cx| match read {
                Ok((file, _pixels)) => this.carry_picture(file, cx),
                Err(why) => this.flash(format!("Couldn't read {name}. {why}"), cx),
            });
        })
        .detach();
    }

    /// Has a picture follow the pointer until it is put down.
    fn carry_picture(&mut self, file: Arc<PictureFile>, cx: &mut Context<Self>) {
        if !self.can_draft() {
            return self.flash("Switch to the schematic first.", cx);
        }
        self.put_back(cx);
        self.tool = "select";
        let (wide, high) = file.size();
        let scale = (LARGEST_AT_FIRST as f64 / wide.max(high)).min(1.0);
        let picture = |at| Picture {
            at,
            scale,
            file,
            src: None,
        };
        self.carry_once(|at| New::Picture(picture(at)), cx);
    }

    /// The pictures that are selected, or the new one that follows the pointer.
    fn pictures_on_show(&self) -> Vec<(SheetItem, Picture)> {
        let (schematic, items) = match self.new_in_hand() {
            Some((schematic, items)) => (schematic, items.to_vec()),
            None => (&*self.design.schematic, self.chosen_on_sheets()),
        };
        let picture = |item: SheetItem| {
            let Item::Picture(n) = item.item else { return None };
            let sheet = schematic.sheets.get(item.sheet as usize)?;
            Some((item, sheet.pictures.get(n as usize)?.clone()))
        };
        items.into_iter().filter_map(picture).collect()
    }

    /// What the properties show while a new picture follows the pointer.
    pub(crate) fn next_picture_properties(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Vec<AnyElement>> {
        self.new_in_hand()?;
        let section = self.picture_section(window, cx)?;
        Some(vec![self.heading("New picture", "On this sheet", vec![]), section])
    }

    /// How large the pictures are, and what is in their files. `None` when there are none.
    pub(crate) fn picture_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let all = self.pictures_on_show();
        all.first()?;
        let [wide, high] = [same(&all, |one| one.1.size().0), same(&all, |one| one.1.size().1)];
        let mut rows = vec![
            self.length_row(Length::PictureWidth, wide, window, cx),
            self.length_row(Length::PictureHeight, high, window, cx),
        ];
        if let [(_, one)] = &all[..] {
            let (wide, high) = one.file.pixels;
            // What it is printed with, once it is as large as it is here.
            let dots = f64::from(one.file.dots_per_inch) / one.scale;
            let facts = vec![
                row("Pixels", format!("{wide} × {high}")),
                row("Resolution", format!("{dots:.0} dpi")),
            ];
            rows.push(pairs(&self.theme, facts));
        }
        Some(self.section("Size", "", rows, window, cx))
    }

    /// Makes the pictures so wide or so high. Their proportions stay.
    pub(super) fn size_pictures(&mut self, side: Length, to: Nm, cx: &mut Context<Self>) -> Result<(), String> {
        let scaled = |(item, picture): (SheetItem, Picture)| {
            let (wide, high) = picture.file.size();
            let own = if side == Length::PictureWidth { wide } else { high };
            (item, Setting::Scale(to as f64 / own))
        };
        let list: Vec<_> = self.pictures_on_show().into_iter().map(scaled).collect();
        let command = Command::Replace(list.clone());
        if self.new_in_hand().is_some() {
            return self.do_in_hand(command, cx).map_err(|why| why.to_string());
        }
        command
            .on(self.drafting.history().schematic())
            .map_err(|why| why.to_string())?;
        self.set_each(list, false, cx);
        Ok(())
    }
}
