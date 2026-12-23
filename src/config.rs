//! The values the editor is tuned by.

use gpui_kit::{Pixels, Size, px};
use std::time::Duration;

/// The variable that names the Python to run ManimGX with, in place of `uv`.
pub const PYTHON: &str = "MANIM_GUI_PYTHON";
/// The release of ManimGX the catalog was made from, and the editor runs.
pub const MANIMGX: &str = "manimgx==0.1.1";
/// The versions of Python that release runs on.
pub const PYTHONS: &str = ">=3.13";
/// The runtime a project imports, and the name it is saved under beside one.
pub const RUNTIME: &str = include_str!("../python/manim_gui.py");
pub const RUNTIME_FILE: &str = "manim_gui.py";

/// The panels, before they are resized.
pub const LIBRARY_WIDTH: Pixels = px(264.);
pub const INSPECTOR_WIDTH: Pixels = px(376.);
pub const TIMELINE_HEIGHT: Pixels = px(300.);
/// The narrowest and the widest a side panel gets.
pub const PANEL_LIMITS: [Pixels; 2] = [px(200.), px(560.)];

/// The column of names in the inspector.
pub const LABEL_WIDTH: Pixels = px(156.);
/// The rows of the lists.
pub const ROW: Pixels = px(32.);
pub const LANE: Pixels = px(30.);
/// The column of names in the timeline.
pub const NAMES_WIDTH: Pixels = px(264.);
/// How far around a layer its handles reach.
pub const HANDLES: Pixels = px(32.);
/// A key's hit area, and the diamond in it.
pub const KEY_REACH: Pixels = px(24.);
pub const KEY_SIZE: Pixels = px(10.);
/// The room before the first second of the timeline, and after the last.
pub const INSET: Pixels = px(20.);
/// How wide the ends of a clip are to a pointer.
pub const EDGE: Pixels = px(8.);
/// How near an edge of something else a dragged time snaps to it.
pub const SNAP: Pixels = px(7.);
/// How far apart the ruler's labels are, at the least.
pub const TICK: f32 = 72.;
/// How far the timeline zooms in.
pub const MAX_ZOOM: f32 = 60.;

/// What takes a file, by the end of the file's name.
pub const MEDIA: &[(&str, &str)] = &[
    ("svg", "SVGMobject"),
    ("png", "ImageMobject"),
    ("jpg", "ImageMobject"),
    ("jpeg", "ImageMobject"),
    ("wav", "Sound"),
    ("mp3", "Sound"),
    ("ogg", "Sound"),
    ("flac", "Sound"),
];

/// How large the picture of something in the library is, how many frames a second it has if it
/// moves, and for how many it rests at its end. The runtime draws it (`GLANCE` there).
pub const GLANCE: Size<Pixels> = Size { width: px(256.), height: px(144.) };
pub const GLANCE_RATE: u64 = 15;
pub const GLANCE_REST: usize = 8;

/// How often the file of the project is looked at for changes from outside.
pub const WATCH: Duration = Duration::from_millis(400);

/// How long a new clip lasts, in seconds.
pub const CLIP_LENGTH: f32 = 1.;
/// The shortest a scene gets, in seconds.
pub const SHORTEST: f32 = 0.1;

/// How many frames a second the preview's mix of the sound has.
pub const MIX_RATE: u32 = 48_000;

/// How far the picture may be from the sound before it is moved, in seconds.
pub const DRIFT: f32 = 0.04;
