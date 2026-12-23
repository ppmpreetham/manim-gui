use super::{Call, Field, KeyPart, Project, Quoted, Value, Verb, unquoted};
use crate::catalog::{NAMES, POSE, SETTINGS, find, method};

fn with_circle() -> Project {
    let mut project = Project::default();
    project.begin();
    let circle = project.add(find("Circle").expect("a circle"), None, 0.0..5.0);
    assert_eq!(circle, Some(0));
    project
}

#[test]
fn names_are_sorted_for_lookup() {
    assert!(NAMES.is_sorted_by_key(|entry| entry.name));
}

#[test]
fn a_layer_is_read_back_as_it_was_written() {
    let project = with_circle();
    let layer = project.record(0).expect("the layer");
    assert_eq!((layer.verb, layer.name, layer.target), (Verb::Layer, "circle", "m.Circle"));
    assert_eq!((layer.start, layer.end), (0.0, 5.0));
}

#[test]
fn a_second_layer_of_a_class_gets_a_free_name() {
    let mut project = with_circle();
    project.add(find("Circle").expect("a circle"), None, 0.0..5.0);
    assert_eq!(project.record(1).expect("the layer").name, "circle_2");
}

#[test]
fn a_parameter_is_set_changed_and_undone() {
    let mut project = with_circle();
    let entry = find("Circle").expect("a circle");
    let radius = &entry.params[0];
    let read =
        |project: &Project| Some(Value::from(project.record(0)?.arg(radius)?.value).to_string());
    project.begin();
    project.set_arg(0, radius, "1.5");
    project.begin();
    project.set_arg(0, radius, "2.0");
    assert_eq!(read(&project).as_deref(), Some("2.0"));
    assert!(project.undo());
    assert_eq!(read(&project).as_deref(), Some("1.5"));
    assert!(project.undo() && project.redo() && project.redo());
    assert_eq!(read(&project).as_deref(), Some("2.0"));
}

#[test]
fn a_drag_is_one_step_however_often_it_moves() {
    let mut project = with_circle();
    let before = project.source().len();
    project.begin();
    for step in 1..50 {
        project.rewind();
        project.write_field(
            Field::Prop(Some(0), &POSE[0]),
            0.0,
            format_args!("({step}.0, 0.0, 0.0)"),
        );
    }
    assert!(project.undo());
    assert_eq!(project.source().len(), before);
}

#[test]
fn keys_stay_in_order_and_blend() {
    let mut project = with_circle();
    project.toggle_key(Some(0), "opacity", 2.0, "1.0");
    project.set_prop(Some(0), "opacity", 0.0, "0.0");
    let (track, _) = project.track(Some(0), "opacity").expect("the track");
    project.edit_key(track, 0, KeyPart::Ease, "m.linear");
    let track = project.record(track).expect("the track");
    assert_eq!(track.keys().map(|key| key.time).sum::<f32>(), 2.0);
    assert_eq!(track.sample(1.0), Some(Value::Number(0.5)));
    assert_eq!(track.sample(9.0), Some(Value::Number(1.0)));
}

#[test]
fn removing_a_layer_takes_what_acts_on_it() {
    let mut project = with_circle();
    let empty = Project::default();
    project.add(find("Create").expect("an animation"), Some(0), 0.0..1.0);
    let shift = method(find("Circle").expect("a circle"), "shift").expect("a method");
    project.add(shift, Some(0), 0.0..0.0);
    project.add(shift, Some(0), 1.0..2.0);
    project.set_prop(Some(0), POSE[0].name, 0.0, POSE[0].default);
    assert_eq!(project.records().filter(|record| record.layer() == "circle").count(), 5);
    project.remove(0);
    assert_eq!(project.source(), empty.source());
}

#[test]
fn renaming_changes_whole_names_only() {
    let mut project = with_circle();
    project.add(find("Circle").expect("a circle"), None, 0.0..5.0);
    project.add(find("Create").expect("an animation"), Some(0), 0.0..1.0);
    project.rename(0, "ring");
    let names = project.records().map(|record| record.layer());
    assert!(names.eq(["ring", "circle_2", "ring"]));
}

#[test]
fn spans_and_flags_change_the_head_alone() {
    let mut project = with_circle();
    project.set_flag(0, "hidden", Some("True"));
    project.set_span(0, 1.0, 2.5);
    let layer = project.record(0).expect("the layer");
    assert!(layer.is("hidden") && layer.start == 1.0 && layer.end == 2.5);
    project.set_flag(0, "hidden", None);
    assert!(!project.record(0).expect("the layer").is("hidden"));
}

#[test]
fn a_duplicate_acts_on_itself() {
    let mut project = with_circle();
    project.add(find("Create").expect("an animation"), Some(0), 0.0..1.0);
    assert_eq!(project.duplicate(0), Some(2));
    assert_eq!(project.record(3).expect("its clip").layer(), "circle_2");
}

#[test]
fn layers_trade_places_with_their_tracks() {
    let mut project = with_circle();
    project.set_prop(Some(0), "scale", 0.0, "2.0");
    project.add(find("Square").expect("a square"), None, 0.0..5.0);
    assert_eq!(project.reorder(0, true), Some(1));
    assert!(project.records().map(|record| record.layer()).eq(["square", "circle", "circle"]));
    assert_eq!(project.reorder(1, false), Some(0));
}

#[test]
fn a_value_set_without_a_key_holds_for_all_time() {
    let mut project = with_circle();
    let scale = Field::Prop(Some(0), &POSE[1]);
    project.write_field(scale, 3.0, "2.0");
    project.write_field(scale, 1.0, "4.0");
    let (_, track) = project.track_of(scale).expect("the track");
    assert!(!track.is_animated() && track.keys().count() == 1);
    assert_eq!(project.read(scale, 0.0), Value::Number(4.0));
}

#[test]
fn an_animated_field_takes_a_key_where_it_is_edited() {
    let mut project = with_circle();
    let scale = Field::Prop(Some(0), &POSE[1]);
    project.toggle_field_key(scale, 1.0);
    project.write_field(scale, 3.0, "2.0");
    assert_eq!(project.read(scale, 2.0), Value::Number(1.5));
    project.toggle_field_key(scale, 1.0);
    project.toggle_field_key(scale, 3.0);
    assert!(project.track_of(scale).is_none());
}

#[test]
fn a_keyed_parameter_is_read_from_its_track() {
    let mut project = with_circle();
    let radius = Field::Arg(0, &find("Circle").expect("a circle").params[0]);
    project.write_field(radius, 0.0, "3.0");
    project.toggle_field_key(radius, 0.0);
    project.write_field(radius, 2.0, "5.0");
    assert_eq!(project.read(radius, 1.0), Value::Number(4.0));
    project.reset(radius);
    assert_eq!(project.read(radius, 1.0), Value::Number(3.0));
}

#[test]
fn moving_a_layer_moves_what_acts_on_it() {
    let mut project = with_circle();
    project.add(find("Create").expect("an animation"), Some(0), 0.0..1.0);
    project.toggle_key(Some(0), "scale", 2.0, "1.0");
    project.shift(0, 1.5);
    let starts = project.records().map(|record| record.start);
    assert!(starts.eq([1.5, 0.0, 1.5]));
    let (_, track) = project.track(Some(0), "scale").expect("the track");
    assert_eq!(track.keys().next().map(|key| key.time), Some(3.5));
}

#[test]
fn a_file_is_a_project_only_with_a_timeline() {
    let source =
        Project::default().source().to_owned() + "        a = self.layer(m.Dot, 0.0, 1.0)()\r\n";
    let project = Project::parse(&source).expect("a project");
    assert_eq!(project.record(0).map(|record| record.name), Some("a"));
    assert!(Project::parse("class Main(Scene): ...").is_none());
}

#[test]
fn settings_are_lines_of_the_project() {
    let mut project = Project::default();
    project.set_setting("m.config.frame_rate", 24);
    project.set_setting("duration", "8.0");
    project.set_scene("ThreeDScene");
    assert_eq!((project.setting("m.config.frame_rate"), project.duration()), ("24", 8.0));
    assert_eq!(project.scene(), "ThreeDScene");
}

#[test]
fn a_setting_the_file_leaves_out_reads_as_its_default() {
    let project = Project::new("class Main(Timeline, m.Scene):\n    duration = 0.0\n".into());
    let high = SETTINGS.iter().find(|param| param.name.ends_with("frame_height"));
    let high = Field::Setting(high.expect("the setting"));
    assert!(project.given(high, 0.).is_none());
    assert_eq!(project.read(high, 0.), Value::Number(8.));
    assert_eq!(project.setting("m.config.pixel_width"), "1920");
    assert!(project.duration() > 0.);
}

#[test]
fn text_is_quoted_so_that_it_is_read_back_the_same() {
    for text in ["plain", "it's", "say \"hi\"", r"\frac{1}{2}"] {
        assert_eq!(unquoted(&Quoted(text).to_string()), Some(text));
    }
}

#[test]
fn a_line_leads_to_its_record() {
    let mut project = with_circle();
    project.add(find("Create").expect("an animation"), Some(0), 0.0..1.0);
    let clip = project.source().lines().position(|line| line.contains("m.Create"));
    assert_eq!(project.on_line(clip.expect("its line") + 1), Some(1));
    assert_eq!(project.on_line(1), None);
    assert_eq!(project.layer_of(1), Some(0));
}

#[test]
fn each_layer_leads_to_what_acts_on_it_in_order() {
    let source = "class Main(Timeline, m.Scene):
    duration = 4.0

    def construct(self):
        b = self.layer(m.Square, 0.0, 4.0)()
        a = self.layer(m.Circle, 0.0, 4.0)()
        self.clip(m.FadeIn, 0.0, 1.0)(
            b,
        )
        self.track(a, \"scale\")(
            (0.0, 1.0, None),
        )
        self.track(b, \"scale\")(
            (0.0, 1.0, None),
        )
        self.track(gone, \"scale\")(
            (0.0, 1.0, None),
        )
        self.track(self.camera, \"zoom\")(
            (0.0, 1.0, None),
        )
";
    let project = Project::parse(source).expect("a project");
    let acts = |layer| project.acts(layer).map(|(at, _)| at);
    assert!(project.layers().map(|(at, _)| at).eq([0, 1]));
    assert!(acts(Some(0)).eq([2, 4]));
    assert!(acts(Some(1)).eq([3]));
    assert!(acts(None).eq([5, 6]));
}

#[test]
fn undo_and_redo_walk_the_same_edits_until_a_new_one() {
    let mut project = Project::default();
    let states = [2.0, 3.0, 4.0].map(|end| {
        project.begin();
        project.add(find("Square").expect("a square"), None, 0.0..end);
        project.source().len()
    });
    assert!(project.undo() && project.undo());
    assert_eq!(project.source().len(), states[0]);
    assert!(project.redo());
    assert_eq!(project.source().len(), states[1]);
    project.begin();
    project.add(find("Circle").expect("a circle"), None, 0.0..1.0);
    assert!(!project.can_redo() && !project.redo());
    while project.undo() {}
    assert_eq!(project.source(), Project::default().source());
}

#[test]
fn a_call_gives_by_position_what_comes_before_the_rest() {
    let call = Call(find("ApplyMethod").expect("an entry"), "it").to_string();
    assert_eq!(call, "m.ApplyMethod(it.shift, m.UP)");
    assert_eq!(Call(find("FadeIn").expect("an entry"), "it").to_string(), "m.FadeIn(it)");
}

#[test]
fn an_outside_change_is_taken_on_as_one_step() {
    let mut project = with_circle();
    let before = project.source().to_owned();
    let theirs = before
        .replace("m.Circle, 0.0", "m.Ellipse, 1.0")
        .replace("duration = 5.0", "duration = 9.5");
    assert!(!project.take_on(&Project::parse(&before).expect("a project")));
    assert!(project.take_on(&Project::parse(&theirs).expect("a project")));
    assert_eq!(project.source(), theirs);
    assert_eq!(project.duration(), 9.5);
    assert!(project.undo());
    assert_eq!(project.source(), before);
    // text that repeats is not counted from both ends
    let twice =
        format!("{before}{}", before.split_at(before.find("        circle").expect("it")).1);
    assert!(project.take_on(&Project::parse(&twice).expect("a project")));
    assert_eq!(project.source(), twice);
    assert!(project.undo() && project.source() == before);
}
