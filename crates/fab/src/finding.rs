//! What the person who asked for the files should know about them.

use std::fmt;
use std::sync::Arc;

use ecad_model::{Point, to_mm};

/// Something that is not in the files, or not in them as it was meant.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub kind: FindingKind,
    /// What it is about, such as the name of a font or of a file.
    pub what: String,
    /// The fixed name of the layer.
    pub layer: Option<Arc<str>>,
    pub at: Option<Point>,
}

/// Why a [`Finding`] is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FindingKind {
    /// The file had something the board does not hold, so it cannot be in the files.
    NotRead,
    /// A text asks for an outline font, and the board has no outlines for it. It is drawn in the
    /// built-in stroke font.
    OutlineFont,
    /// A text has a variable nobody knows. It is drawn as written.
    UnknownVariable,
    /// The stroke font lacks a letter. A question mark is drawn.
    MissingLetter,
    /// A copper area has no copper, so it is missing from the files.
    UnfilledZone,
    /// Nothing is drawn on the board's edge.
    NoOutline,
    /// Some holes are to be closed or cut wider in a way that the files do not say, or only in a comment.
    HolesToFinish,
    /// A place is too far out for the files. It is left out.
    TooFar,
    /// The folder already held this file. It is not part of the set and was left alone.
    OtherFile,
    /// Something to know about one of the files, in words of its own.
    Note,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = &self.what;
        match self.kind {
            FindingKind::NotRead => write!(f, "Left out: {what}")?,
            FindingKind::OutlineFont => {
                write!(f, "Font “{what}” is not stored in the board. The built-in font is used")?
            }
            FindingKind::UnknownVariable => write!(f, "Unknown variable {what} is drawn as written")?,
            FindingKind::MissingLetter => write!(f, "The font has no “{what}”. A question mark is drawn")?,
            FindingKind::UnfilledZone => write!(f, "Copper area {what} is not filled")?,
            FindingKind::NoOutline => write!(f, "The board has no outline")?,
            FindingKind::HolesToFinish => write!(f, "{what}, which makers may not see in the files. Tell yours")?,
            FindingKind::TooFar => write!(f, "{what} is too far out to be in the files")?,
            FindingKind::OtherFile => write!(f, "{what} was already in the folder and is not part of this set")?,
            FindingKind::Note => f.write_str(what.trim_end_matches('.'))?,
        }
        if let Some(layer) = &self.layer {
            write!(f, ", on {layer}")?;
        }
        if let Some(at) = self.at {
            write!(f, ", at {:.2}, {:.2} mm", to_mm(at.x), to_mm(at.y))?;
        }
        Ok(())
    }
}
