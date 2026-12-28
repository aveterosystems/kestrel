//! The two tools of the agent that makes 3D models: reading documents and making a model.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use ecad_assist::{Answer, Tool, Tools};
use serde_json::Value;

use super::{
    Known, Reader, datasheets,
    makers::{LOOK, MODEL},
};

/// See the [module](self).
pub(super) struct Few {
    reader: Arc<Reader>,
    /// A model was made with them.
    pub has_made: AtomicBool,
}

impl Few {
    pub fn new(reader: Arc<Reader>) -> Self {
        Self {
            reader,
            has_made: AtomicBool::new(false),
        }
    }

    /// The design to work on. While the user looks at a stage the draft stays as they see it, so that is waited for.
    fn known(&self) -> Result<Arc<Known>, String> {
        loop {
            let known = self.reader.known().ok_or("No project is open.")?;
            if known.is_stopped() {
                return Err("Stopped.".to_owned());
            }
            if !self.reader.held.load(Ordering::Relaxed) {
                return Ok(known);
            }
            thread::sleep(LOOK);
        }
    }
}

impl Tools for Few {
    fn list(&self) -> Vec<Tool> {
        let mut all = self.reader.list();
        all.retain(|tool| [datasheets::NAME, MODEL].contains(&tool.name));
        all
    }

    fn call(&self, name: &str, given: &Value) -> Result<String, String> {
        self.answer(name, given).map(|answer| answer.text)
    }

    fn answer(&self, name: &str, given: &Value) -> Result<Answer, String> {
        if ![datasheets::NAME, MODEL].contains(&name) {
            return Err(super::no_tool(name));
        }
        if name == datasheets::NAME {
            return self.reader.answer(name, given);
        }
        // It tries until the model is right, so the panel shows the work as one step and not each of the calls.
        let known = self.known()?;
        let answer = self.reader.ask(name, given, &known, &|_| ())?;
        // Without lines it only asked what the footprint is like.
        if !answer.pictures.is_empty() {
            self.has_made.store(true, Ordering::Relaxed);
        }
        Ok(Answer {
            text: answer.text,
            pictures: answer.pictures,
        })
    }
}
