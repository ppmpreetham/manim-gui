//! The parameters that are the timeline's own, over what ManimGX has.

use super::{
    Param,
    Type::{self, Angle, Choice, Color, Easing, Integer, Number, Object, Point, Text},
};

const fn param(name: &'static str, kind: Type, default: &'static str, doc: &'static str) -> Param {
    Param { name, kind, default, sample: "", doc, many: false }
}

/// The pose every layer has.
pub static POSE: [Param; 5] = [
    param("position", Point, "(0.0, 0.0, 0.0)", "How far it is moved from where it was made."),
    param("scale", Number, "1.0", "Its size, over the size it was made at."),
    param(
        "rotation",
        Angle,
        "0.0",
        "Degrees it is turned by: a number, or one for each of x, y and z.",
    ),
    param("opacity", Number, "1.0", "How much of it is seen, from 0 to 1."),
    param("anchor", Point, "(0.0, 0.0, 0.0)", "What it turns and grows about, from its center."),
];

/// What of the camera can be keyed.
pub static CAMERA: [Param; 11] = [
    param("position", Point, "(0.0, 0.0, 0.0)", "What it looks at."),
    param("zoom", Number, "1.0", "How close it looks."),
    param("phi", Angle, "0.0", "How far it is tilted from the vertical, in a 3D scene."),
    param("theta", Angle, "-90.0", "How far it is turned around the vertical, in a 3D scene."),
    param("gamma", Angle, "0.0", "How far it is rolled, in a 3D scene."),
    param("focal_distance", Number, "20.0", "How far it stands from what it looks at."),
    param("exposure", Number, "1.0", "How much light it takes in."),
    param("bloom", Number, "0.0", "How much bright parts glow."),
    param("ambient_occlusion", Number, "0.0", "How dark corners get."),
    param("ambient_occlusion_radius", Number, "0.3", "How far corners reach."),
    param("background_opacity", Number, "1.0", "How much of the background is seen."),
];

/// What a method takes, over its own parameters, when it is animated.
pub static ACT: [Param; 2] = [
    param("rate_func", Easing, "m.smooth", "How the change goes over its time."),
    param("path_arc", Number, "0.0", "The angle, in radians, of the arc points move along."),
];

/// What of the whole project can be set.
pub static SETTINGS: [Param; 10] = [
    param("duration", Number, "5.0", "How many seconds the scene lasts."),
    param("m.config.pixel_width", Integer, "1920", "How wide the video is."),
    param("m.config.pixel_height", Integer, "1080", "How high the video is."),
    param("m.config.frame_rate", Integer, "60", "How many frames a second has."),
    param("m.config.background_color", Color, "\"#000000\"", "The color behind everything."),
    param("m.config.background_opacity", Number, "1.0", "How much of the background is seen."),
    param("m.config.frame_height", Number, "8.0", "How many units the picture is high."),
    param("m.config.simulation_rate", Integer, "60", "How many steps of physics a second has."),
    param(
        "preset",
        Choice(&PRESETS),
        "\"medium\"",
        "How hard the export tries to make a small file.",
    ),
    param("crf", Number, "23.0", "How much quality the export gives up: 0 for none, 51 for all."),
];

const PRESETS: [&str; 8] = [
    "\"ultrafast\"",
    "\"superfast\"",
    "\"veryfast\"",
    "\"fast\"",
    "\"medium\"",
    "\"slow\"",
    "\"slower\"",
    "\"veryslow\"",
];

/// The parts of a record's head, and of a key.
pub static NAME: Param = param("name", Text, "", "What the project calls it: a Python name.");
pub static PARENT: Param = param("parent", Object, "None", "The layer whose pose it follows.");
pub static START: Param = param("start", Number, "0.0", "When it begins, in seconds.");
pub static END: Param = param("end", Number, "0.0", "When it ends, in seconds.");
pub static SCENE: Param = param("scene", Object, "Scene", "The kind of scene it is.");
pub static TIME: Param = param("time", Number, "0.0", "When the property has the value.");
pub static VALUE: Param = param("value", Number, "0.0", "What the property is at that time.");
pub static EASE: Param = param("ease", Easing, "m.smooth", "How it goes to the next key.");
