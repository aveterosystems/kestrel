//! What it writes down for a tool before that can begin. A large circuit takes a minute or more, in which nothing else
//! would be seen to happen.

use ecad_actions::find;

use super::Talk;

pub(super) struct Preparing {
    /// What it is for, such as "the circuit".
    object: &'static str,
    letters: usize,
}

impl Preparing {
    /// Such as "Preparing the circuit, 12k characters so far".
    pub fn in_words(&self) -> String {
        match self.letters / 1000 {
            0 => format!("Preparing {}", self.object),
            thousands => format!("Preparing {}, {thousands}k characters so far", self.object),
        }
    }
}

impl Talk {
    /// It begins to write what a tool is to be given, so what it said before is complete. What only reads is given
    /// little, and says what it does soon enough.
    pub(in crate::assistant) fn prepare(&mut self, tool: &str) {
        self.settle();
        if let Some(run) = &mut self.run {
            run.preparing = find(tool).map(|kind| Preparing {
                object: kind.object,
                letters: 0,
            });
        }
    }

    /// So much more of it is written.
    pub(in crate::assistant) fn prepared(&mut self, letters: usize) {
        if let Some(preparing) = self.run.as_mut().and_then(|run| run.preparing.as_mut()) {
            preparing.letters += letters;
        }
    }
}
