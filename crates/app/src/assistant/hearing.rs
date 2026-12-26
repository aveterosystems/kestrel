//! What comes back from Claude Code and the tools, put into the conversation.

use std::sync::Arc;

use ecad_assist::Event;
use gpui::{Context, px};

use super::{Account, Assistant, Said, asking::Heard, tools::Known, words::Words};
use crate::workspace::Workspace;

impl Workspace {
    pub(super) fn hear_from_agent(&mut self, heard: Heard, cx: &mut Context<Self>) {
        // It stays at the end only for someone who is there already.
        let scroll = self.scroll("assistant");
        let is_at_end = scroll.offset().y <= px(24.) - scroll.max_offset().y;
        self.assistant.hear(heard);
        if is_at_end {
            scroll.scroll_to_bottom();
        }
        cx.notify();
    }
}

impl Assistant {
    pub(super) fn hear(&mut self, heard: Heard) {
        match heard {
            Heard::Step(step) => {
                let same = |said: &&mut Said| matches!(said, Said::Step(old) if old.id == step.id);
                match self.talk.iter_mut().rev().find(same) {
                    Some(said) => *said = Said::Step(step),
                    // The end of one that was stopped, which nobody waits for.
                    None if step.is_done => {}
                    None => {
                        self.is_busy = true;
                        self.talk.push(Said::Step(step));
                    }
                }
            }
            Heard::Agent(event) => self.hear_event(event),
        }
    }

    fn hear_event(&mut self, event: Event) {
        match event {
            Event::Words(more) => {
                // One that was said while it answered gets an answer after that one.
                self.is_busy = true;
                self.answer(|text| text.push_str(&more));
            }
            Event::Paragraph => self.answer(|text| {
                if !text.is_empty() {
                    text.push_str("\n\n");
                }
            }),
            Event::Done => {
                self.is_busy = false;
                if self.known().is_some_and(|known| known.is_stopped()) {
                    self.talk.push(Said::Stopped);
                }
            }
            Event::SignedOut => {
                let account = std::mem::take(&mut self.account);
                self.account = match account {
                    Account::SignedIn(program) => Account::SignedOut(program),
                    other => other,
                };
                self.agent = None;
                self.is_busy = false;
            }
            Event::Failed(why) => {
                self.is_busy = false;
                self.talk.push(Said::Note(why));
            }
            Event::Ended(why) => {
                self.agent = None;
                if std::mem::take(&mut self.is_busy) {
                    let why = if why.is_empty() {
                        String::new()
                    } else {
                        format!(" It said: {why}")
                    };
                    self.talk
                        .push(Said::Note(format!("Claude Code stopped before it answered.{why}")));
                }
            }
        }
        if !self.is_busy {
            // What a tool was working out when the answer was stopped is not coming any more.
            self.talk
                .retain(|said| !matches!(said, Said::Step(step) if !step.is_done));
        }
    }

    /// What the tools read for the question on its way.
    pub(super) fn known(&self) -> Option<Arc<Known>> {
        self.known.lock().ok().and_then(|known| known.clone())
    }

    /// Adds to the answer that is being given, or begins one.
    fn answer(&mut self, add: impl FnOnce(&mut String)) {
        if !matches!(self.talk.last(), Some(Said::Answer(_))) {
            self.talk.push(Said::Answer(Words::default()));
        }
        let known = self.known();
        if let Some(Said::Answer(words)) = self.talk.last_mut() {
            add(&mut words.text);
            words.read(|name, is_marked| known.as_ref().is_some_and(|known| known.is_name(name, is_marked)));
        }
    }
}
