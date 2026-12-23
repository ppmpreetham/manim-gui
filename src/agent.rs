//! The editor without its window, for agents: a server of the Model Context Protocol on the
//! standard streams. Its tools look things up in ManimGX, change a project the way the editor
//! does, and show what it looks like. A window that has the same file open follows along.

mod change;

use crate::{
    catalog::{Entry, METHODS, Role, alike, shelf},
    engine::{Answer, Answers, Link, Ready},
    project::Project,
};
use change::{change, text};
use serde_json::{Value, from_str, json};
use std::{
    fmt::{Display, Write as _},
    fs::read_to_string,
    io::{Result as Done, Write as _, stdin, stdout},
    path::{Path, absolute},
};

/// What went wrong, for the agent to read.
type Tried<T> = Result<T, String>;

/// The most entries a search lists.
const LISTED: usize = 60;

const GUIDE: &str = "\
Makes and edits animations: manim-gui projects, which are Manim scenes in Python (`import manimgx as m`).
Work in a loop: `find` what Manim has, `edit` the project, `look` at a few times of it, fix, and \
`export` at the end. The user may have the same file open in the manim-gui window; it shows each \
edit at once, and they can undo it there.
A project is a list of records over a timeline, numbered from 0:
- layer: a mobject with a name, shown from its start to its end. Later layers are in front.
- clip: an animation (FadeIn, Create, Transform...) of a layer, over a span of time.
- act: a method of a layer (shift, rotate...) animated over a span; modify: one called as it is made.
- at: a call of the scene at a time.
- track: the keyframes of a property, each `(time, value, ease)`.
Values are Python source: `2.0`, `m.RED`, `\"#3366CC\"`, `(1.0, 0.0, 0.0)`, `'text'` with its quotes. \
The picture is 8 units high and, at 16:9, 14.2 wide, with (0, 0, 0) in the middle.
You may also edit the file as text, if every record keeps the shape it has.";

/// Answers requests until there are no more.
///
/// # Errors
/// If the streams fail.
pub fn serve() -> Done<()> {
    let mut agent = Agent { engine: None };
    for line in stdin().lines() {
        let line = line?;
        let reply = match from_str::<Value>(&line) {
            Ok(request) => {
                // what has no id is only told, and is not answered
                let Some(id) = request.get("id") else { continue };
                match agent.answer(text(&request, "method"), &request["params"]) {
                    Some(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                    None => refusal(id, -32601, "there is no such method"),
                }
            }
            Err(error) => refusal(&Value::Null, -32700, error),
        };
        let mut out = stdout().lock();
        writeln!(out, "{reply}")?;
        out.flush()?;
    }
    Ok(())
}

fn refusal(id: &Value, code: i32, why: impl Display) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": why.to_string() } })
}

/// ManimGX, once something had to be drawn.
struct Agent {
    engine: Option<(Link<Ready>, Answers)>,
}

impl Agent {
    fn answer(&mut self, method: &str, params: &Value) -> Option<Value> {
        Some(match method {
            "initialize" => json!({
                "protocolVersion": params.get("protocolVersion").unwrap_or(&json!("2025-06-18")),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "manim-gui", "version": env!("CARGO_PKG_VERSION") },
                "instructions": GUIDE,
            }),
            "ping" => json!({}),
            "tools/list" => tools(),
            "tools/call" => {
                let content = self.call(text(params, "name"), &params["arguments"]);
                match content {
                    Ok(content) => json!({ "content": [content] }),
                    Err(why) => json!({ "content": [said(&why)], "isError": true }),
                }
            }
            _ => return None,
        })
    }

    fn call(&mut self, tool: &str, given: &Value) -> Tried<Value> {
        if tool == "find" {
            return Ok(said(&find(text(given, "query"))));
        }
        let path = absolute(text(given, "path")).map_err(|error| format!("path: {error}"))?;
        match tool {
            "read" => Ok(said(&outline(&open(&path)?))),
            "edit" => {
                let mut project = if path.exists() { open(&path)? } else { Project::default() };
                let edits = given["edits"].as_array().ok_or("edits must be a list")?;
                // all of them or none: a file is never left half changed
                for (nth, edit) in edits.iter().enumerate() {
                    change(&mut project, edit)
                        .map_err(|why| format!("Nothing was changed. Edit {nth}: {why}"))?;
                }
                project.save_to(&path).map_err(|error| format!("Not saved: {error}"))?;
                Ok(said(&outline(&project)))
            }
            "look" => {
                let (project, time) = (open(&path)?, given["time"].as_f64().unwrap_or(0.));
                self.ask(
                    |link| link.picture(&path, time as f32, project.source()),
                    |answer| match answer {
                        Answer::Picture(png) => {
                            Some(json!({ "type": "image", "mimeType": "image/png", "data": png }))
                        }
                        _ => None,
                    },
                )
            }
            "export" => {
                let video = absolute(text(given, "video")).map_err(|error| error.to_string())?;
                let (project, video) = (open(&path)?, video.with_extension("mp4"));
                self.ask(
                    |link| link.export(&path, &video, project.source()),
                    |answer| match answer {
                        Answer::Exported(video) => Some(said(&format!("Exported to {video}"))),
                        _ => None,
                    },
                )
            }
            _ => Err(format!("there is no tool {tool:?}")),
        }
    }

    /// Asks ManimGX for something and waits for it, starting ManimGX the first time.
    fn ask(
        &mut self,
        request: impl FnOnce(&mut Link<Ready>) -> Done<()>,
        wanted: impl Fn(Answer<'_>) -> Option<Value>,
    ) -> Tried<Value> {
        let gone = |error| format!("Manim does not run, which needs `uv`: {error}");
        let (mut link, mut answers) = match self.engine.take() {
            Some(engine) => engine,
            None => start().map_err(gone)?,
        };
        request(&mut link).map_err(gone)?;
        let got = loop {
            answers = answers.next().map_err(gone)?;
            match answers.view() {
                Answer::Failed { line, message } => break Err(format!("Line {line}: {message}")),
                answer => {
                    if let Some(got) = wanted(answer) {
                        break Ok(got);
                    }
                }
            }
        };
        self.engine = Some((link, answers));
        got
    }
}

fn start() -> Done<(Link<Ready>, Answers)> {
    let (link, mut answers) = Link::start()?;
    loop {
        answers = answers.next()?;
        if let Answer::Ready(ready) = answers.view() {
            return Ok((link.ready(ready), answers));
        }
    }
}

fn said(text: &str) -> Value {
    json!({ "type": "text", "text": text })
}

fn open(path: &Path) -> Tried<Project> {
    let source = read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    Project::parse(&source)
        .ok_or_else(|| "that scene was not made with manim-gui: it has no `Timeline`".into())
}

/// The project as the editor reads it: its settings, then its records with their numbers.
fn outline(project: &Project) -> String {
    let mut out = project.settings().to_owned();
    for (at, record) in project.records().enumerate() {
        // writing to a string cannot fail
        let _ = write!(out, "[{at}]\n{}", record.text());
    }
    out
}

/// What of ManimGX has a name like `query`; with that very name, all about it.
fn find(query: &str) -> String {
    let all = || shelf().chain(METHODS);
    let mut out = String::new();
    for entry in all().filter(|entry| entry.name.eq_ignore_ascii_case(query)).take(4) {
        about(&mut out, entry);
        for param in entry.all_params() {
            let many = if param.many { " (any number)" } else { "" };
            let needed = if param.sample.is_empty() { "" } else { " needed" };
            let (name, kind, default, doc) = (param.name, &param.kind, param.default, param.doc);
            let _ = writeln!(out, "    {name}{many}: {kind:?} = {default}{needed}. {doc}");
        }
    }
    let like = |entry: &&Entry| {
        !entry.name.eq_ignore_ascii_case(query)
            && (alike(entry.name, query) || alike(entry.section, query))
    };
    all().filter(like).take(LISTED).for_each(|entry| about(&mut out, entry));
    let more = all().filter(like).count().saturating_sub(LISTED);
    if more > 0 {
        let _ = writeln!(out, "and {more} more: search for something narrower");
    }
    if out.is_empty() { "Manim has nothing by that name.".into() } else { out }
}

fn about(out: &mut String, entry: &Entry) {
    let kind = match entry.role {
        Role::Mobject => "layer",
        Role::Animation => "clip",
        Role::Method => "method",
        Role::Call => "scene call",
        Role::Scene => "scene",
        Role::Function | Role::Query | Role::Value | Role::Constant => "value",
    };
    let dot = if entry.owner.is_empty() { "" } else { "." };
    let _ = writeln!(out, "{}{dot}{} ({kind}): {}", entry.owner, entry.name, entry.doc);
}

fn tools() -> Value {
    let path = json!({ "type": "string", "description": "The project's file, a .py, in full" });
    let of = "A layer by its name, any record by its number, \"camera\", or \"project\"";
    json!({ "tools": [
        {
            "name": "find",
            "description": "Finds shapes, animations, methods, colors' functions and scene calls of \
                Manim by a part of their name. The full name also gives every parameter.",
            "inputSchema": {
                "type": "object",
                "properties": { "query": { "type": "string" } },
                "required": ["query"],
            },
            "annotations": { "readOnlyHint": true },
        },
        {
            "name": "read",
            "description": "Reads a project: its settings, and its records with their numbers.",
            "inputSchema": {
                "type": "object", "properties": { "path": path }, "required": ["path"],
            },
            "annotations": { "readOnlyHint": true },
        },
        {
            "name": "edit",
            "description": "Changes a project, in order and all or nothing; makes the file if there \
                is none. Gives back the project. Numbers of records may change after each edit.\n\
                add: what (Circle, FadeIn, shift...), layer (what it acts on), name (of a new \
                layer), start, end, args. A method without a start is called as the layer is made.\n\
                set: of, args; with `at` the values become keyframes at that time, eased by `ease` \
                to the next. Args are parameters, or for a layer also position, scale, rotation, \
                opacity, anchor, parent, name, start and end; for the project duration, \
                pixel_width, background_color, scene...\n\
                remove: of. A layer goes with all that acts on it.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": path,
                    "edits": { "type": "array", "items": {
                        "type": "object",
                        "properties": {
                            "do": { "enum": ["add", "set", "remove"] },
                            "what": { "type": "string" },
                            "layer": { "type": "string" },
                            "name": { "type": "string" },
                            "of": { "type": ["string", "integer"], "description": of },
                            "start": { "type": "number" },
                            "end": { "type": "number" },
                            "at": { "type": "number" },
                            "ease": { "type": "string", "description": "m.smooth, m.linear..." },
                            "args": {
                                "type": "object",
                                "description": "Values by parameter, strings being Python source",
                            },
                        },
                        "required": ["do"],
                    } },
                },
                "required": ["path", "edits"],
            },
        },
        {
            "name": "look",
            "description": "Shows the picture at a time in seconds, or what is wrong and where.",
            "inputSchema": {
                "type": "object",
                "properties": { "path": path, "time": { "type": "number" } },
                "required": ["path", "time"],
            },
            "annotations": { "readOnlyHint": true },
        },
        {
            "name": "export",
            "description": "Writes the video, over one that is there.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": path,
                    "video": { "type": "string", "description": "The .mp4 to write, in full" },
                },
                "required": ["path", "video"],
            },
        },
    ] })
}

#[cfg(test)]
mod tests;
