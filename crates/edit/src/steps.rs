//! The steps done to one small thing that is edited whole, such as a footprint or a symbol of a library, to undo and
//! redo. Each step keeps the whole thing after it, as such things are small.

use std::sync::Arc;

/// A thing as it was opened, then after each step.
#[derive(Clone, Debug)]
pub struct Steps<T> {
    states: Vec<Arc<T>>,
    /// The name and number of each step.
    steps: Vec<(&'static str, u64)>,
    /// How many steps are done. The rest were undone and can be redone.
    done: usize,
    next: u64,
}

impl<T: PartialEq> Steps<T> {
    pub fn new(first: T) -> Self {
        Self {
            states: vec![Arc::new(first)],
            steps: vec![],
            done: 0,
            next: 1,
        }
    }

    /// The thing as it is now.
    pub fn now(&self) -> &Arc<T> {
        &self.states[self.done]
    }

    /// The number of the last step that is done, or 0. The thing is as saved when this is what it was then.
    pub fn version(&self) -> u64 {
        self.done.checked_sub(1).map_or(0, |last| self.steps[last].1)
    }

    /// Makes a step to `state`, dropping the steps that were undone. Nothing happens when it is no change.
    pub fn push(&mut self, name: &'static str, state: T) {
        if state == **self.now() {
            return;
        }
        self.states.truncate(self.done + 1);
        self.steps.truncate(self.done);
        self.states.push(Arc::new(state));
        self.steps.push((name, self.next));
        self.next += 1;
        self.done += 1;
    }

    /// The name of the step that undo would take back.
    pub fn to_undo(&self) -> Option<&'static str> {
        self.done.checked_sub(1).map(|last| self.steps[last].0)
    }

    pub fn to_redo(&self) -> Option<&'static str> {
        self.steps.get(self.done).map(|step| step.0)
    }

    /// Takes back the last step. False when there is none.
    pub fn undo(&mut self) -> bool {
        let can = self.done > 0;
        self.done -= usize::from(can);
        can
    }

    pub fn redo(&mut self) -> bool {
        let can = self.done < self.steps.len();
        self.done += usize::from(can);
        can
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_undo_redo_and_drop_what_was_undone() {
        let mut steps = Steps::new(0);
        steps.push("same", 0);
        assert_eq!((steps.version(), steps.to_undo()), (0, None));
        steps.push("one", 1);
        steps.push("two", 2);
        assert!(steps.undo());
        assert_eq!((**steps.now(), steps.to_redo(), steps.version()), (1, Some("two"), 1));
        steps.push("three", 3);
        assert_eq!((steps.to_redo(), steps.version()), (None, 3));
        assert!(steps.undo() && steps.undo() && !steps.undo());
        assert_eq!(**steps.now(), 0);
        assert!(steps.redo());
        assert_eq!(**steps.now(), 1);
    }
}
