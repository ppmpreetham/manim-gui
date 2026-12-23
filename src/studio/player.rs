//! What is on the screen, and what to ask the engine for next so that it is what it should be.

use super::label::label;
use crate::{
    config::DRIFT,
    engine::{Answer, Answers, Booting, Link, Ready},
    project::Project,
    sound::Speaker,
};
use gpui_kit::{
    Bounds, DevicePixels, DynamicTexture, Pixels, SharedString, Size, Window, point, px, size,
};
use std::{
    io::Result,
    mem::replace,
    path::{Path, PathBuf},
    time::Instant,
};

/// The engine, as far as it has come.
pub enum Engine {
    Booting(Link<Booting>),
    Live(Link<Ready>),
    Gone,
}

/// Why the picture is not of the project as it is.
pub struct Fault {
    pub line: usize,
    pub message: SharedString,
}

/// A frame of a revision of the project.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Shot {
    revision: u32,
    frame: u32,
}

/// The preview: its clock, its picture, and the engine that draws it.
pub struct Player {
    pub engine: Engine,
    pub time: f32,
    pub fault: Option<Fault>,
    pub muted: bool,
    /// Why nothing is heard, if it should be.
    pub silence: Option<SharedString>,
    /// The mix of the take, and what plays it, if it has one.
    mix: Option<PathBuf>,
    speaker: Option<Speaker>,
    /// When playing began, and at what time of the scene.
    playing: Option<(Instant, f32)>,
    /// The one texture every frame is drawn into, and its size.
    picture: Option<(DynamicTexture, Size<DevicePixels>)>,
    boxes: Vec<u8>,
    /// How many frames the boxes are of: all of the take's, or one.
    boxed: u32,
    rate: f32,
    /// The revision the engine has recorded, and the shot on the screen.
    taken: Option<u32>,
    shown: Option<Shot>,
    asked: Option<Shot>,
    taking: Option<u32>,
    /// How many answers are still to come.
    waiting: u32,
}

impl Player {
    pub fn new(engine: Engine, time: f32) -> Self {
        Self {
            engine,
            time,
            fault: None,
            muted: false,
            silence: None,
            mix: None,
            speaker: None,
            playing: None,
            picture: None,
            boxes: Vec::new(),
            boxed: 0,
            rate: 30.,
            taken: None,
            shown: None,
            asked: None,
            taking: None,
            waiting: 0,
        }
    }

    pub const fn is_playing(&self) -> bool {
        self.playing.is_some()
    }

    /// Whether the picture has yet to catch up with the project.
    pub fn is_behind(&self, project: &Project) -> bool {
        self.taken != Some(project.revision())
    }

    /// The picture, for the viewer to paint.
    pub fn picture(&self) -> Option<DynamicTexture> {
        self.picture.map(|(texture, _)| texture)
    }

    pub fn play(&mut self, on: bool, duration: f32) {
        let from = if self.time >= duration - 1. / self.rate { 0. } else { self.time };
        self.playing = on.then(|| (Instant::now(), from));
        self.silence = None;
        self.hush();
    }

    /// Moves the clock on, around to the start at the end. The sound is not moved to the picture,
    /// as that would be heard: the picture goes to where the sound is.
    pub fn tick(&mut self, duration: f32) {
        let Some((began, from)) = self.playing else { return };
        let clock = from + began.elapsed().as_secs_f32();
        let heard = self.speaker.as_ref().and_then(Speaker::time);
        let time = heard.filter(|heard| (heard - clock).abs() > DRIFT).unwrap_or(clock);
        if time >= duration {
            self.seek(time % duration);
        } else if time == clock {
            self.time = time;
        } else {
            self.playing = Some((Instant::now(), time));
            self.time = time;
        }
    }

    /// Starts the sound where it should be heard, and stops it where not: it is of a take, so it
    /// waits for one of the project as it is.
    pub fn hear(&mut self, project: &Project, dragging: bool) {
        let heard = self.is_playing() && !self.muted && !dragging && !self.is_behind(project);
        self.speaker.take_if(|speaker| self.mix.is_none() || speaker.is_lost());
        let Some(mix) = self.mix.as_deref().filter(|_| self.silence.is_none()) else { return };
        let speaker = self.speaker.get_or_insert_with(Speaker::open);
        if !heard {
            speaker.stop();
        } else if let Err(error) = speaker.play(mix, self.time) {
            self.silence = Some(label(error));
            self.speaker = None;
        }
    }

    fn hush(&mut self) {
        if let Some(speaker) = &mut self.speaker {
            speaker.stop();
        }
    }

    /// Goes to a time; playing goes on from there.
    pub fn seek(&mut self, time: f32) {
        self.time = time;
        self.playing = self.playing.map(|_| (Instant::now(), time));
        self.hush();
    }

    /// Where a layer is in the picture as shown, each side from 0 to 1.
    pub fn box_of(&self, layer: usize) -> Option<Bounds<f32>> {
        const SIDE: usize = size_of::<f32>();
        let layers = self.boxes.len() / (4 * SIDE) / self.boxed.max(1) as usize;
        let frame = if self.boxed > 1 { self.shown?.frame.min(self.boxed - 1) } else { 0 };
        let at = (frame as usize * layers + layer) * 4;
        let side = |nth: usize| {
            let bytes = self.boxes.as_chunks::<SIDE>().0.get(at + nth)?;
            Some(f32::from_le_bytes(*bytes)).filter(|side| side.is_finite())
        };
        let (left, top) = (side(0)?, side(1)?);
        (layer < layers).then_some(Bounds {
            origin: point(left, top),
            size: size(side(2)? - left, side(3)? - top),
        })
    }

    /// Asks for what the screen should show next, if anything. While `dragging`, only stills are
    /// asked for: a recording would be out of date before it is done.
    pub fn catch_up(&mut self, project: &Project, path: &Path, dragging: bool) -> Result<()> {
        let Engine::Live(link) = &mut self.engine else { return Ok(()) };
        let revision = project.revision();
        let want = Shot { revision, frame: frame_at(self.time, self.rate) };
        let overtaken = self.taking.is_some_and(|taking| {
            self.waiting == 1
                && (taking != revision || (self.playing.is_none() && self.shown != Some(want)))
        });
        if self.waiting > 0 && !overtaken {
            return Ok(());
        }
        // while it plays every picture is due, so after one of an edit the take goes first.
        let takes = self.taken != Some(revision) && !dragging;
        let seen = self.shown.is_some_and(|shown| shown.revision == revision);
        if self.shown != Some(want) && !(takes && seen && self.playing.is_some()) {
            self.asked = Some(want);
            self.taking = None;
            self.waiting += 1;
            return if self.taken == Some(revision) && self.fault.is_none() {
                link.frame(want.frame)
            } else {
                link.still(path, self.time, project.source())
            };
        }
        if takes {
            self.taking = Some(revision);
            self.waiting += 1;
            return link.take(path, project.source());
        }
        Ok(())
    }

    /// Takes in an answer of the engine.
    pub fn answer(&mut self, answer: Answer<'_>, window: &mut Window) {
        let last = self.waiting <= 1;
        match answer {
            Answer::Ready(ready) => {
                self.engine = match replace(&mut self.engine, Engine::Gone) {
                    Engine::Booting(link) => Engine::Live(link.ready(ready)),
                    other => other,
                };
                return;
            }
            Answer::Boxes(boxes) => return self.keep_boxes(boxes, 1),
            Answer::Sound(mix) => {
                self.hush();
                self.silence = None;
                self.mix = (!mix.is_empty()).then(|| mix.into());
                return;
            }
            Answer::Take { frames, rate, boxes } if last => {
                self.keep_boxes(boxes, frames);
                self.rate = rate;
                self.taken = self.taking.take();
                self.fault = None;
            }
            Answer::Frame { width, height, pixels } => {
                self.draw(
                    size(width, height).map(|side| DevicePixels(side as i32)),
                    pixels,
                    window,
                );
                self.shown = self.asked;
            }
            Answer::Failed { line, message } if last => {
                self.fault =
                    Some(Fault { line: line as usize, message: SharedString::new(message) });
                self.shown = self.asked;
                self.taken = self.taking.take().or(self.asked.map(|shot| shot.revision));
            }
            _ => {}
        }
        self.waiting = self.waiting.saturating_sub(1);
    }

    fn keep_boxes(&mut self, boxes: &[u8], frames: u32) {
        self.boxes.clear();
        self.boxes.extend_from_slice(boxes);
        self.boxed = frames;
    }

    /// Draws a frame over the last one, in the same texture unless its size has changed.
    fn draw(&mut self, size: Size<DevicePixels>, pixels: &[u8], window: &mut Window) {
        let stride = size.width.0.unsigned_abs() * 4;
        if let Some((texture, _)) = self.picture.filter(|(_, old)| *old == size) {
            let all = Bounds { origin: point(DevicePixels(0), DevicePixels(0)), size };
            if window.update_dynamic_texture(texture, all, pixels, stride).is_ok() {
                return;
            }
        }
        if let Some((texture, _)) = self.picture.take() {
            window.remove_dynamic_texture(texture);
        }
        let texture = window.create_dynamic_texture(size, pixels, stride);
        self.picture = texture.ok().map(|texture| (texture, size));
    }
}

/// The first frame that is not before a time, so that what starts then is in it.
fn frame_at(time: f32, rate: f32) -> u32 {
    (time * rate - 0.01).ceil() as u32
}

/// The largest bounds of a shape inside others, in the middle of them.
pub fn fit(outer: Bounds<Pixels>, aspect: f32) -> Bounds<Pixels> {
    let width = outer.size.width.min(outer.size.height * aspect).max(px(1.));
    Bounds::centered_at(outer.center(), size(width, width / aspect))
}

/// Starts an engine for a player.
pub fn boot() -> Result<(Engine, Answers)> {
    Link::start().map(|(link, answers)| (Engine::Booting(link), answers))
}

#[cfg(test)]
mod tests {
    use super::frame_at;

    #[test]
    fn the_frame_shown_is_never_before_the_playhead() {
        for step in 0..3600_u32 {
            let time = step as f32 / 60.;
            assert_eq!(frame_at(time, 60.), step);
            assert_eq!(frame_at(time, 30.), step.div_ceil(2));
        }
    }
}
