//! Printing the drawing that is in use, as the same PDF the Export window makes. On macOS the system's print dialogue
//! opens over it. Windows and Linux have no such dialogue that takes a PDF, so there the PDF opens in the program the
//! system reads PDFs with, to be printed from there.

use ecad_fab::Progress;
use gpui::Context;

use crate::{background::in_background, workspace::Workspace};

impl Workspace {
    /// Makes the PDF of the schematic when that is in use, and of the board otherwise, then prints it.
    pub(crate) fn print(&mut self, cx: &mut Context<Self>) {
        if self.export.printing.is_some() {
            return;
        }
        let schematic = self.sheet_active() || !self.design.has_board;
        let choices = &self.settings.export;
        let options = choices.options(
            &self.design,
            self.export.without,
            self.settings.bom.now.choice(),
            vec![],
        );
        let drawings = self.drawings(schematic, !schematic, &options);
        let made = in_background(move || drawings.make(&Progress::default()), cx);
        let task = cx.spawn(async move |this, cx| {
            let pdf = match made.await {
                Some(Some(Ok(mut files))) if !files.is_empty() => Ok(files.remove(0)),
                Some(Some(Ok(_))) => Err("There is nothing to print.".to_owned()),
                Some(Some(Err(why))) => Err(why),
                _ => Err("The PDF could not be made, because of a fault in this program.".to_owned()),
            };
            // Outside any update, as the dialogue runs the system's events until it closes.
            let shown = pdf.and_then(|file| show(file, cx));
            let _ = this.update(cx, |this, cx| {
                this.export.printing = None;
                match shown {
                    Ok(Some(note)) => this.flash(note, cx),
                    Ok(None) => {}
                    Err(why) => this.flash(why, cx),
                }
            });
        });
        self.export.printing = Some(task);
        self.flash(
            if schematic {
                "Preparing the schematic…"
            } else {
                "Preparing the board…"
            },
            cx,
        );
    }
}

#[cfg(target_os = "macos")]
fn show(file: ecad_fab::File, _: &mut gpui::AsyncApp) -> Result<Option<&'static str>, String> {
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::NSPrintInfo;
    use objc2_foundation::NSData;
    use objc2_pdf_kit::{PDFDocument, PDFPrintScalingMode};

    let fault = || "The print dialogue could not be opened.".to_owned();
    // Tasks of the window run on the main thread.
    let main = MainThreadMarker::new().ok_or_else(fault)?;
    let data = NSData::with_bytes(&file.contents);
    // SAFETY: the data is a whole PDF that lives as long as the document, which copies what it needs.
    let document = unsafe { PDFDocument::initWithData(PDFDocument::alloc(), &data) }.ok_or_else(fault)?;
    let info = NSPrintInfo::sharedPrintInfo();
    let scale = PDFPrintScalingMode::PageScaleDownToFit;
    // SAFETY: called on the main thread, which the marker proves, with a document and settings that are alive.
    let operation =
        unsafe { document.printOperationForPrintInfo_scalingMode_autoRotate(Some(&info), scale, true, main) };
    operation.ok_or_else(fault)?.runOperation();
    Ok(None)
}

#[cfg(not(target_os = "macos"))]
fn show(file: ecad_fab::File, cx: &mut gpui::AsyncApp) -> Result<Option<&'static str>, String> {
    let folder = std::env::temp_dir().join(format!("{}-print", crate::NAME.to_lowercase()));
    let path = folder.join(&file.name);
    let written = std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&path, &file.contents));
    written.map_err(|e| format!("The PDF to print could not be written: {e}."))?;
    cx.update(|cx| cx.open_with_system(&path));
    Ok(Some("The PDF is open in your PDF reader. Print it from there."))
}
