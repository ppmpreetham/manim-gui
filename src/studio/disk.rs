//! The file of the project as others change it: an agent, or an editor of text. What they write is
//! taken in as one edit, so it shows at once and can be undone.

use super::{Studio, label::label};
use crate::{config::WATCH, project::Project};
use gpui_kit::{Context, Window, component::notification::Notification};
use std::{
    fs::{metadata, read_to_string},
    path::Path,
    time::SystemTime,
};

/// When a file was last written.
pub(super) fn written(path: &Path) -> Option<SystemTime> {
    metadata(path).and_then(|about| about.modified()).ok()
}

impl Studio {
    /// Looks at the file now and then, for as long as the editor is open.
    pub(super) fn watch(window: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(WATCH).await;
                if this.update_in(cx, Self::look_at_file).is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    fn look_at_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.path.as_deref().filter(|_| self.drag.is_none()) else { return };
        let now = written(path);
        if now.is_none() || now == self.written {
            return;
        }
        let Ok(source) = read_to_string(path) else { return };
        self.written = now;
        // a file that is only half written is no project yet, and is seen again once it is whole
        let Some(theirs) = Project::parse(&source) else { return };
        let unsaved = self.is_unsaved();
        if !self.project.take_on(&theirs) {
            return;
        }
        self.saved = self.project.revision();
        self.editing = None;
        self.chosen.keep_below(self.project.count());
        if unsaved {
            let note = "The file was changed outside. Undo brings back what you had not saved.";
            self.report(Notification::info(label(note)), window, cx);
        }
        cx.notify();
    }
}
