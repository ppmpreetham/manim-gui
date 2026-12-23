//! Every parameter in the catalog can be set, read back, keyed where it is a layer's, and undone.

use super::{Field, Project, Value, params};
use crate::catalog::{CAMERA, Entry, METHODS, NAMES, POSE, Param, Role, SETTINGS, Type};

/// A value of each type, unlike what a parameter has by itself.
fn other(kind: &Type) -> &'static str {
    match kind {
        Type::Number | Type::Angle => "2.25",
        Type::Integer => "7",
        Type::Bool => "False",
        Type::Color => "m.RED",
        Type::Point => "(1.0, 2.0, 0.0)",
        Type::Text => "\"a, (b\"",
        Type::File => "r\"C:\\a, b.svg\"",
        Type::Easing => "m.linear",
        Type::Object => "m.Dot(radius=0.5)",
        Type::Choice(choices) => choices.last().expect("a choice"),
        Type::Code => "lambda t: (t, [t, 1])",
    }
}

fn set(project: &mut Project, field: Field, time: f32, about: &str) {
    let value = other(project.kind_of(field));
    project.write_field(field, time, value);
    let read = project.read(field, time).to_string();
    assert_eq!(read, Value::from(value).to_string(), "{about}.{}", field.param().name);
}

/// Sets a field and, if it can be animated, sets it again at a key.
fn edit(project: &mut Project, field: Field, about: &str) -> usize {
    set(project, field, 0., about);
    if project.can_key(field) {
        project.toggle_field_key(field, 1.);
        set(project, field, 2., about);
        let (_, track) = project.track_of(field).expect("a track");
        assert_eq!(track.keys().count(), 2, "{about}.{}", field.param().name);
        project.reset(field);
        assert!(project.track_of(field).is_none(), "{about}.{}", field.param().name);
    }
    1
}

/// A project with a layer that an entry can act on.
fn ground(entry: &Entry) -> Project {
    let has = |class: &&Entry| class.role == Role::Mobject && entry.is_of(class);
    let class = NAMES
        .iter()
        .find(|name| name.name == "Circle")
        .filter(|class| entry.role != Role::Method || has(class));
    let class = class.or_else(|| NAMES.iter().find(has)).expect("a class with the method");
    let mut project = Project::default();
    project.add(class, None, 0.0..4.0);
    project
}

fn edit_all(entry: &'static Entry) -> usize {
    let mut project = ground(entry);
    let before = project.source().to_owned();
    project.begin();
    let at = project.add(entry, Some(0), 1.0..2.0).expect("a record");
    let found = project.record(at).and_then(|record| record.entry()).expect("its entry");
    assert_eq!(found.name, entry.name);
    let all = |project: &Project| params(&project.record(at).expect("the record"));
    let edited = all(&project)
        .map(|param: &'static Param| {
            if !param.many {
                return edit(&mut project, Field::Arg(at, param), entry.name);
            }
            project.push_arg(at, other(&param.kind));
            let record = project.record(at).expect("the record");
            let last = record.items().take_while(|item| item.key.is_none()).count() - 1;
            set(&mut project, Field::Item(at, last, param), 0., entry.name);
            1
        })
        .sum();
    assert!(project.undo());
    assert_eq!(project.source(), before, "{}", entry.name);
    edited
}

#[test]
fn every_parameter_of_the_catalog_can_be_edited_and_undone() {
    let made = |entry: &&Entry| {
        matches!(entry.role, Role::Mobject | Role::Animation | Role::Method | Role::Call)
    };
    let entries = || NAMES.iter().chain(METHODS.iter()).filter(made);
    let edited: usize = entries().map(edit_all).sum();
    let listed: usize = entries().map(|entry| entry.all_params().count()).sum();
    assert!(edited >= listed);
    println!("{edited} parameters of {} entries", entries().count());
}

#[test]
fn every_property_of_a_layer_the_camera_and_the_project_can_be_edited() {
    let mut project = Project::default();
    project.add(NAMES.iter().find(|entry| entry.name == "Circle").expect("one"), None, 0.0..4.0);
    for param in &POSE {
        edit(&mut project, Field::Prop(Some(0), param), "layer");
    }
    for param in &CAMERA {
        edit(&mut project, Field::Prop(None, param), "camera");
    }
    for param in &SETTINGS {
        set(&mut project, Field::Setting(param), 0., "project");
    }
}
