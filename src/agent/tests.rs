use super::{Agent, change, find, outline};
use crate::project::Project;
use serde_json::{Value, json};
use std::{env::temp_dir, fs::remove_dir_all, process::id};

fn made(edits: &[Value]) -> Project {
    let mut project = Project::default();
    edits.iter().for_each(|edit| change(&mut project, edit).expect("an edit"));
    project
}

#[test]
fn a_scene_is_made_of_edits() {
    let project = made(&[
        json!({ "do": "set", "of": "project", "args": { "duration": 3, "pixel_width": 1280 } }),
        json!({ "do": "add", "what": "Circle", "name": "ball", "args": { "color": "m.RED" } }),
        json!({ "do": "add", "what": "FadeIn", "layer": "ball", "end": 1 }),
        json!({ "do": "add", "what": "rotate", "layer": "ball", "start": 1, "end": 2 }),
        json!({ "do": "set", "of": "ball", "at": 0, "args": { "position": [0, 0, 0] } }),
        json!({ "do": "set", "of": "ball", "at": 2, "ease": "m.linear",
            "args": { "position": [2, 1, 0], "opacity": 0.5 } }),
    ]);
    let source = outline(&project);
    for part in [
        "duration = 3",
        "m.config.pixel_width = 1280",
        "ball = self.layer(m.Circle, 0.0, 3.0)(",
        "color=m.RED",
        "self.clip(m.FadeIn, 0.0, 1.0)(",
        "self.act(ball.rotate, 1.0, 2.0)(",
        "(0.0, (0, 0, 0), m.smooth),\n            (2.0, (2, 1, 0), m.linear),",
        "(2.0, 0.5, m.linear)",
    ] {
        assert!(source.contains(part), "{part} is not in\n{source}");
    }
}

#[test]
fn what_cannot_be_is_told() {
    for (edit, why) in [
        (json!({ "do": "add", "what": "Sqare" }), "ManimGX has no"),
        (json!({ "do": "add", "what": "FadeIn" }), "needs a layer"),
        (json!({ "do": "add", "what": "Circle", "name": "square" }), "cannot be named"),
        (json!({ "do": "add", "what": "Circle", "start": 2, "end": 1 }), "cannot be from"),
        (json!({ "do": "set", "of": "circle", "args": {} }), "no layer"),
        (json!({ "do": "set", "of": "square", "args": { "radius": 1 } }), "has no \"radius\""),
        (json!({ "do": "set", "of": "square", "args": { "color": "1\n2" } }), "one line"),
        (json!({ "do": "remove", "of": 7 }), "no record 7"),
        (json!({ "do": "move" }), "do must be"),
    ] {
        let mut project = made(&[json!({ "do": "add", "what": "Square" })]);
        let told = change(&mut project, &edit).expect_err("an error");
        assert!(told.contains(why), "{told}");
    }
}

#[test]
fn a_file_is_changed_by_all_edits_or_none() {
    let folder = temp_dir().join(format!("manim-gui-agent-{}", id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    let path = folder.join("scene.py");
    let mut agent = Agent { engine: None };
    let mut edit = |edits: Value| agent.call("edit", &json!({ "path": path, "edits": edits }));
    let square = json!({ "do": "add", "what": "Square" });
    edit(json!([square])).expect("a new file");
    let told = edit(json!([square, { "do": "remove", "of": "circle" }])).expect_err("an error");
    assert!(told.starts_with("Nothing was changed. Edit 1"), "{told}");
    let read = agent.call("read", &json!({ "path": path })).expect("the file");
    assert_eq!(read["text"].as_str().map(|text| text.matches("m.Square").count()), Some(1));
    remove_dir_all(folder).expect("no folder");
}

#[test]
fn the_catalog_is_searched() {
    let circle = find("circle");
    assert!(circle.contains("Circle (layer): ") && circle.contains("radius: Number"));
    assert!(circle.contains("\nArrowCircleTip (layer): "));
    assert!(find("nothing like it").starts_with("ManimGX has nothing"));
}

#[test]
fn the_protocol_is_spoken() {
    let mut agent = Agent { engine: None };
    let hello = agent.answer("initialize", &json!({ "protocolVersion": "x" })).expect("a hello");
    assert_eq!(hello["protocolVersion"], "x");
    let tools = agent.answer("tools/list", &Value::Null).expect("the tools");
    assert_eq!(tools["tools"].as_array().map(Vec::len), Some(5));
    let call = json!({ "name": "read", "arguments": { "path": "no such file.py" } });
    assert_eq!(agent.answer("tools/call", &call).expect("an answer")["isError"], true);
    assert!(agent.answer("resources/list", &Value::Null).is_none());
}
