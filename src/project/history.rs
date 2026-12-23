//! Undo and redo: one tape of what each edit replaced and wrote, and how far along it we are.

use std::ops::Range;

/// An edit: at `at`, `old` bytes became `new` bytes. The tape has the new text, then the old.
struct Cut {
    at: usize,
    old: usize,
    new: usize,
    step: u32,
}

/// The edits made so far; those of one step are undone together.
#[derive(Default)]
pub(super) struct History {
    text: String,
    cuts: Vec<Cut>,
    /// How many of the edits are in the source, and how much of the text is theirs.
    done: usize,
    read: usize,
    step: u32,
}

impl History {
    /// Begins a step: the edits until the next one are undone as one.
    pub fn begin(&mut self) {
        self.step += 1;
    }

    /// The end of the tape, for the text of the next edit to be added to. What was undone before
    /// can no longer be redone.
    pub fn draft(&mut self) -> &mut String {
        self.forget();
        &mut self.text
    }

    /// Puts the draft in the place of a range of the source.
    pub fn commit(&mut self, source: &mut String, range: Range<usize>) {
        let (at, old, drafted) = (range.start, range.len(), self.read..self.text.len());
        self.text.push_str(&source[at..range.end]);
        source.replace_range(range, &self.text[drafted.start..drafted.end]);
        self.cuts.push(Cut { at, old, new: drafted.len(), step: self.step });
        self.done += 1;
        self.read = self.text.len();
    }

    /// Takes back what the present step has done so far.
    pub fn rewind(&mut self, source: &mut String) {
        if self.last().is_some_and(|cut| cut.step == self.step) {
            self.undo(source);
            self.forget();
        }
    }

    pub fn undo(&mut self, source: &mut String) -> bool {
        let Some(step) = self.last().map(|cut| cut.step) else { return false };
        while let Some(&Cut { at, old, new, .. }) = self.last().filter(|cut| cut.step == step) {
            source.replace_range(at..at + new, &self.text[self.read - old..self.read]);
            self.done -= 1;
            self.read -= old + new;
        }
        true
    }

    pub fn redo(&mut self, source: &mut String) -> bool {
        let Some(step) = self.cuts.get(self.done).map(|cut| cut.step) else { return false };
        while let Some(&Cut { at, old, new, .. }) =
            self.cuts.get(self.done).filter(|cut| cut.step == step)
        {
            source.replace_range(at..at + old, &self.text[self.read..self.read + new]);
            self.done += 1;
            self.read += new + old;
        }
        true
    }

    pub const fn can_undo(&self) -> bool {
        self.done > 0
    }

    pub fn can_redo(&self) -> bool {
        self.done < self.cuts.len()
    }

    /// The last edit that is in the source.
    fn last(&self) -> Option<&Cut> {
        self.cuts[..self.done].last()
    }

    /// Drops the edits that were undone.
    fn forget(&mut self) {
        self.cuts.truncate(self.done);
        self.text.truncate(self.read);
    }
}
