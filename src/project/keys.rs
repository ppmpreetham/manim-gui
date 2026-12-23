//! The edits of keyframes. A property without a track is its default; a track with one key that
//! holds is a value set for all time; any other track is animated.

use super::{HOLD, Number, Project, SMOOTH, draft::Draft};

/// What of a key a control shows and changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyPart {
    Time,
    Value,
    Ease,
}

impl Project {
    /// Gives a property a value: at a time if it is animated, for all time if not.
    pub fn set_prop(&mut self, layer: Option<usize>, prop: &str, time: f32, value: &str) {
        match self.track(layer, prop) {
            Some((at, track)) if !track.is_animated() => {
                self.edit_key(at, 0, KeyPart::Value, value);
            }
            Some(_) => self.put_key(layer, prop, time, value, SMOOTH),
            None => self.put_key(layer, prop, 0., value, HOLD),
        }
    }

    /// Adds a key at a time, animating the property from then on, or removes the one there.
    pub fn toggle_key(&mut self, layer: Option<usize>, prop: &str, time: f32, value: &str) {
        let Some((at, track)) = self.track(layer, prop) else {
            return self.put_key(layer, prop, time, value, SMOOTH);
        };
        let (animated, here) = (track.is_animated(), track.key_at(time));
        match here {
            Some(nth) if animated => self.remove_key(at, nth),
            None if animated => self.put_key(layer, prop, time, value, SMOOTH),
            _ => {
                self.remove(at);
                self.put_key(layer, prop, time, value, SMOOTH);
            }
        }
    }

    /// Writes a key into a property's track in order of time, over the one that is there.
    fn put_key(&mut self, layer: Option<usize>, prop: &str, time: f32, value: &str, ease: &str) {
        let Some((_, track)) = self.script.track(layer, prop) else {
            let name = self.script.name(layer);
            let (target, at) = if name.is_empty() {
                ("self.camera", self.end())
            } else {
                (name, self.end_of(name))
            };
            Draft::new(self.history.draft())
                .head("", "track", format_args!("{target}, \"{prop}\""))
                .key(time, value, ease)
                .close();
            return self.commit(at..at);
        };
        let same = track.key_at(time).and_then(|nth| track.keys().nth(nth));
        let before = track.keys().take_while(|key| key.time <= time).last();
        let ease = same.as_ref().or(before.as_ref()).map_or(ease, |key| key.ease);
        let next = track.keys().find(|key| key.time > time);
        let after = next.map_or(track.body.end, |key| key.line.start - 1);
        let range = same.map_or(after..after, |key| key.line.start - 1..key.line.end - 1);
        Draft::item_into(self.history.draft(), format_args!("({}, {value}, {ease})", Number(time)));
        self.commit(range);
    }

    /// Writes a part of a key.
    pub fn edit_key(&mut self, track: usize, nth: usize, part: KeyPart, text: &str) {
        let key = self.script.record(track).and_then(|record| record.keys().nth(nth));
        let Some(key) = key else { return };
        let range = key.line.start - 1..key.line.end - 1;
        let time = Number(key.time);
        let out = self.history.draft();
        match part {
            KeyPart::Time => {
                Draft::item_into(out, format_args!("({text}, {}, {})", key.value, key.ease))
            }
            KeyPart::Value => Draft::item_into(out, format_args!("({time}, {text}, {})", key.ease)),
            KeyPart::Ease => Draft::item_into(out, format_args!("({time}, {}, {text})", key.value)),
        }
        self.commit(range);
    }

    /// Moves a key in time.
    pub fn move_key(&mut self, track: usize, nth: usize, by: f32) {
        let key = self.script.record(track).and_then(|record| record.keys().nth(nth));
        let Some(key) = key else { return };
        let (value, ease, time) = (key.value, key.ease, Number((key.time + by).max(0.)));
        Draft::item_into(self.history.draft(), format_args!("({time}, {value}, {ease})"));
        self.commit(key.line.start - 1..key.line.end - 1);
    }

    /// Removes a key, and with its last key the track.
    pub fn remove_key(&mut self, track: usize, nth: usize) {
        match self.record(track).map(|record| record.keys().count()) {
            Some(0 | 1) => self.remove(track),
            Some(_) => self.remove_item(track, nth),
            None => {}
        }
    }
}
