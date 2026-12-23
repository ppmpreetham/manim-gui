//! One edit of an agent, made with what the editor makes its own with.

use super::Tried;
use crate::{
    catalog::{CAMERA, Entry, POSE, Param, Role, SETTINGS, bare, call, find, method},
    config::CLIP_LENGTH,
    project::{Field, KeyPart, Project, Verb, params},
};
use serde_json::Value;
use std::fmt::{Display, Formatter, Result};

/// The text of a member, or nothing.
pub fn text<'a>(from: &'a Value, name: &str) -> &'a str {
    from[name].as_str().unwrap_or("")
}

/// Makes one edit.
pub fn change(project: &mut Project, edit: &Value) -> Tried<()> {
    match text(edit, "do") {
        "add" => add(project, edit),
        "set" => set(project, target(project, &edit["of"])?, edit),
        "remove" => match target(project, &edit["of"])? {
            Target::Record(at) => {
                project.remove(at);
                Ok(())
            }
            Target::Camera | Target::Project => Err("only a layer or a record can go".into()),
        },
        other => Err(format!("do must be add, set or remove, not {other:?}")),
    }
}

/// What an edit is of.
#[derive(Clone, Copy)]
enum Target {
    Project,
    Camera,
    Record(usize),
}

fn target(project: &Project, of: &Value) -> Tried<Target> {
    if let Some(at) = of.as_u64().and_then(|at| usize::try_from(at).ok()) {
        let there = at < project.count();
        return there.then_some(Target::Record(at)).ok_or_else(|| format!("no record {at}"));
    }
    match of.as_str() {
        Some("camera") => Ok(Target::Camera),
        Some("project") => Ok(Target::Project),
        Some(name) => layer(project, name).map(Target::Record),
        None => Err("of must be a name or a number".into()),
    }
}

fn layer(project: &Project, name: &str) -> Tried<usize> {
    let named = project.layers().find(|(_, layer)| layer.name == name);
    named.map(|(at, _)| at).ok_or_else(|| format!("there is no layer {name:?}"))
}

fn add(project: &mut Project, edit: &Value) -> Tried<()> {
    let on = match text(edit, "layer") {
        "" => None,
        name => Some(layer(project, name)?),
    };
    let what = text(edit, "what");
    let entry = entry(project, what, on)?;
    if on.is_none() && entry.role != Role::Mobject && entry.takes_layer() {
        return Err(format!("{what} needs a layer to act on"));
    }
    let given = |name: &str| edit[name].as_f64().map(|time| time as f32);
    let start = given("start").unwrap_or(0.);
    let end = given("end").unwrap_or(match entry.role {
        Role::Mobject => project.duration(),
        Role::Method if given("start").is_none() => start,
        _ => start + CLIP_LENGTH,
    });
    if start < 0. || end < start {
        return Err(format!("it cannot be from {start} to {end}"));
    }
    let at = project.add(entry, on, start..end);
    let at = at.ok_or_else(|| format!("{what} is a value, for a parameter"))?;
    let name = text(edit, "name");
    if !name.is_empty() {
        project.write_field(Field::Name(at), 0., name);
        if project.name(at) != name {
            return Err(format!("a layer cannot be named {name:?}, or one is already"));
        }
    }
    set(project, Target::Record(at), edit)
}

/// What is to be added: a method if there is a layer that has it, or else what goes by the name.
fn entry(project: &Project, what: &str, on: Option<usize>) -> Tried<&'static Entry> {
    let what = bare(what);
    let class = on.and_then(|at| project.record(at)?.entry());
    class
        .and_then(|class| method(class, what))
        .or_else(|| find(what))
        .or_else(|| call(what))
        .ok_or_else(|| format!("ManimGX has no {what:?} for that; `find` lists what it has"))
}

fn set(project: &mut Project, of: Target, edit: &Value) -> Tried<()> {
    let Some(args) = edit["args"].as_object() else {
        let bare_add = edit["args"].is_null() && text(edit, "do") == "add";
        return if bare_add { Ok(()) } else { Err("args must be values by parameter".into()) };
    };
    for (name, value) in args {
        let field = field(project, of, name)?;
        let source = Source(value);
        if source.to_string().contains('\n') {
            return Err(format!("{name}: a value has to be on one line"));
        }
        match edit["at"].as_f64() {
            None => project.write_field(field, 0., source),
            Some(time) => key(project, field, time as f32, source, text(edit, "ease"))
                .ok_or_else(|| format!("{name} cannot have keyframes"))?,
        }
    }
    Ok(())
}

/// Gives a field a value at a time, animating it from then on.
fn key(
    project: &mut Project,
    field: Field,
    time: f32,
    value: Source<'_>,
    ease: &str,
) -> Option<()> {
    let keyed = |project: &Project| {
        let (track, record) = project.track_of(field).filter(|(_, track)| track.is_animated())?;
        Some((track, record.key_at(time)?))
    };
    if !project.can_key(field) {
        return None;
    }
    if keyed(project).is_none() {
        project.toggle_field_key(field, time);
    }
    project.write_field(field, time, value);
    if !ease.is_empty() {
        let (track, nth) = keyed(project)?;
        project.write_field(Field::Key(track, nth, KeyPart::Ease), time, ease);
    }
    Some(())
}

fn field(project: &Project, of: Target, name: &str) -> Tried<Field> {
    let named = |params: &'static [Param]| params.iter().find(|param| param.name == name);
    let found = match of {
        Target::Project if name == "scene" => Some(Field::Scene),
        Target::Project => {
            let own = |param: &&Param| param.name.rsplit('.').next() == name.rsplit('.').next();
            SETTINGS.iter().find(own).map(Field::Setting)
        }
        Target::Camera => named(&CAMERA).map(|param| Field::Prop(None, param)),
        Target::Record(at) => {
            let record = project.record(at).ok_or("it is gone")?;
            let is_layer = record.verb == Verb::Layer;
            match name {
                "name" if is_layer => Some(Field::Name(at)),
                "parent" if is_layer => Some(Field::Parent(at)),
                "start" if record.verb != Verb::Track => Some(Field::Start(at)),
                "end" if record.verb != Verb::Track => Some(Field::End(at)),
                _ => named(&POSE)
                    .filter(|_| is_layer)
                    .map(|param| Field::Prop(Some(at), param))
                    .or_else(|| {
                        let mut own = params(&record);
                        own.find(|param| param.name == name).map(|param| Field::Arg(at, param))
                    }),
            }
        }
    };
    found.ok_or_else(|| format!("it has no {name:?}; `find` lists the parameters of a class"))
}

/// A value of JSON as Python has it: text is source already, and a list is a point.
struct Source<'a>(&'a Value);

impl Display for Source<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        match self.0 {
            Value::String(source) => f.write_str(source),
            Value::Bool(on) => f.write_str(if *on { "True" } else { "False" }),
            Value::Null => f.write_str("None"),
            Value::Array(items) => {
                f.write_str("(")?;
                items.iter().enumerate().try_for_each(|(nth, item)| {
                    write!(f, "{}{}", if nth > 0 { ", " } else { "" }, Source(item))
                })?;
                f.write_str(if items.len() == 1 { ",)" } else { ")" })
            }
            other => other.fmt(f),
        }
    }
}
