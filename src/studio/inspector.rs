//! The inspector: every parameter of what is selected, each with its control and its keyframes.

use super::{
    Selection, Studio,
    commands::Edit,
    goods::Goods,
    graph::graph,
    label::{Words, label},
};
use crate::{
    catalog::{CAMERA, POSE, Param, SETTINGS, Type, easing},
    config::{LABEL_WIDTH, ROW},
    project::{Field, KeyPart, Record, Value, Verb, params},
};
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled,
    assets::IconName,
    component::{
        ActiveTheme, Sizable, StyledExt,
        button::{Button, ButtonVariants},
        h_flex,
        menu::ContextMenuExt,
        tooltip::Tooltip,
        v_flex,
    },
    div,
    prelude::FluentBuilder,
    uniform_list,
};
use std::{iter::once, ops::Range};

/// A line of the inspector.
#[derive(Clone, Copy)]
enum Line {
    Heading(&'static str),
    /// A method called on the layer as it is made.
    Modifier(usize, &'static str),
    Field(Field),
    /// Where another value goes, of a parameter that takes many.
    More(usize, &'static Param),
}

impl Studio {
    pub(super) fn inspector(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let count = self.lines().count();
        let rows = cx.processor(|this, range: Range<usize>, _, cx| {
            this.lines()
                .skip(range.start)
                .take(range.len())
                .map(|line| this.line(line, cx))
                .collect()
        });
        v_flex()
            .id("inspector")
            .size_full()
            .bg(cx.theme().sidebar)
            .drag_over::<Goods>(|style, _, _, cx| style.bg(cx.theme().drop_target))
            .on_drop(cx.listener(|this, goods: &Goods, window, cx| {
                this.drop_on_layer(*goods, window, cx);
            }))
            .child(self.heading(cx))
            .when_some(self.curve(), |panel, points| panel.child(graph(points, cx)))
            .child(uniform_list("lines", count, rows).flex_1())
    }

    /// What is selected, and what it is.
    fn heading(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let record = self.selected().and_then(|at| self.project.record(at));
        let (title, doc) = match (&record, self.chosen.main()) {
            (_, Selection::Camera) => ("Camera".into(), "What the scene is seen through."),
            (Some(record), _) => {
                let doc = record.entry().map_or("A property, over time.", |entry| entry.doc);
                (
                    match record.verb {
                        Verb::Track => label(Words(record.title())),
                        _ => SharedString::new(record.title()),
                    },
                    doc,
                )
            }
            _ => ("Project".into(), "Select something to see its parameters."),
        };
        let others = self.chosen.count().saturating_sub(1);
        v_flex()
            .id("heading")
            .px_3()
            .py_2()
            .gap_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(h_flex().gap_2().child(div().font_semibold().truncate().child(title)).when(
                others > 0,
                |line| {
                    let note = label(format_args!("and {others} more, changed together"));
                    line.child(div().text_xs().text_color(cx.theme().blue).child(note))
                },
            ))
            .child(div().text_xs().text_color(cx.theme().muted_foreground).line_clamp(2).child(doc))
            .tooltip(move |window, cx| Tooltip::new(doc).build(window, cx))
    }

    /// The curve of the easing that is selected.
    fn curve(&self) -> Option<&'static [f32]> {
        let field = self.easing_field()?;
        let Value::Code(source) = self.project.read(field, 0.) else { return None };
        easing(source).map(|curve| &curve.points[..])
    }

    /// Everything there is to edit about what is selected.
    fn lines(&self) -> impl Iterator<Item = Line> {
        let project = (self.chosen.main() == Selection::Project).then(|| {
            let scene = [Line::Heading("Scene"), Line::Field(Field::Scene)];
            scene.into_iter().chain(SETTINGS.iter().map(|param| Line::Field(Field::Setting(param))))
        });
        let camera = (self.chosen.main() == Selection::Camera).then(|| {
            let props = CAMERA.iter().map(|param| Line::Field(Field::Prop(None, param)));
            once(Line::Heading("Camera")).chain(props)
        });
        let record = self.selected().and_then(|at| Some((at, self.project.record(at)?)));
        let record = record.into_iter().flat_map(|(at, record)| self.lines_of(at, &record));
        project.into_iter().flatten().chain(camera.into_iter().flatten()).chain(record)
    }

    fn lines_of(&self, at: usize, record: &Record<'_>) -> impl Iterator<Item = Line> + use<'_> {
        let layer = record.verb == Verb::Layer;
        let spans = matches!(record.verb, Verb::Layer | Verb::Clip | Verb::Act);
        let head = [
            (record.verb != Verb::Track).then_some(Line::Heading(if layer {
                "Layer"
            } else {
                "Timing"
            })),
            layer.then_some(Line::Field(Field::Name(at))),
            layer.then_some(Line::Field(Field::Parent(at))),
            (spans || record.verb == Verb::At).then_some(Line::Field(Field::Start(at))),
            spans.then_some(Line::Field(Field::End(at))),
        ];
        let pose = layer.then(|| {
            let props = POSE.iter().map(move |param| Line::Field(Field::Prop(Some(at), param)));
            once(Line::Heading("Transform")).chain(props)
        });
        let modifiers = layer.then(|| self.project.acts(Some(at))).into_iter().flatten();
        let modifiers = modifiers.filter(|(_, record)| record.verb == Verb::Modify);
        let modifiers = modifiers.flat_map(move |(at, record)| {
            let name = record.entry().map_or("method", |entry| entry.name);
            once(Line::Modifier(at, name)).chain(arguments(at, &record))
        });
        let own = record.entry().into_iter().flat_map({
            let arguments = arguments(at, record);
            let mut arguments = Some(arguments);
            move |entry| {
                once(Line::Heading(entry.name)).chain(arguments.take().into_iter().flatten())
            }
        });
        let keys = (0..if record.verb == Verb::Track { record.keys().count() } else { 0 })
            .flat_map(move |nth| {
                let parts = [KeyPart::Time, KeyPart::Value, KeyPart::Ease];
                once(Line::Heading("Key"))
                    .chain(parts.map(|part| Line::Field(Field::Key(at, nth, part))))
            });
        head.into_iter()
            .flatten()
            .chain(pose.into_iter().flatten())
            .chain(modifiers)
            .chain(own)
            .chain(keys)
    }

    fn line(&self, line: Line, cx: &mut Context<Self>) -> AnyElement {
        let row = h_flex().w_full().h(ROW).px_3().gap_2();
        match line {
            Line::Heading(name) => row
                .text_xs()
                .font_semibold()
                .text_color(cx.theme().muted_foreground)
                .child(name)
                .into_any_element(),
            Line::Modifier(at, name) => row
                .id(("modifier", at))
                .justify_between()
                .child(h_flex().gap_2().child(IconName::WandSparkles).child(name))
                .child(
                    Button::new("remove")
                        .ghost()
                        .xsmall()
                        .icon(IconName::X)
                        .tooltip("Remove")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.edit(cx, |project, _| project.remove(at));
                        })),
                )
                .into_any_element(),
            Line::More(at, param) => row
                .id(("more", at))
                .child(
                    Button::new("add")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Plus)
                        .label(label(format_args!("Add to {}", param.name)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let sample = if param.kind == Type::Text { "\"\"" } else { "m.Dot()" };
                            let sample =
                                if param.kind == Type::Point { "(0.0, 0.0, 0.0)" } else { sample };
                            this.edit(cx, |project, _| project.push_arg(at, sample));
                        })),
                )
                .into_any_element(),
            Line::Field(field) => self.field_line(field, cx).into_any_element(),
        }
    }

    /// A field: what it is called, its control, and its key at the playhead.
    fn field_line(&self, field: Field, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let param = field.param();
        let given = self.project.given(field, self.player.time).is_some();
        let name = param.name.rsplit('.').next().unwrap_or(param.name);
        let doc = param.doc;
        let place = match field {
            Field::Item(at, nth, _) | Field::Key(at, nth, _) => at * 1000 + nth,
            Field::Arg(at, _) => at,
            _ => 0,
        };
        let can_key = self.project.can_key(field);
        h_flex()
            .id((param.name, place))
            .w_full()
            .h(ROW)
            .px_3()
            .gap_2()
            .drag_over::<Goods>(|style, _, _, cx| style.bg(cx.theme().drop_target))
            .on_drop(cx.listener(move |this, goods: &Goods, window, cx| {
                cx.stop_propagation();
                this.drop_on(*goods, field, window, cx);
            }))
            .child(
                div()
                    .id("label")
                    .w(LABEL_WIDTH)
                    .flex_none()
                    .truncate()
                    .when(!given, |label| label.text_color(cx.theme().muted_foreground))
                    .child(label(Words(name)))
                    .when(!doc.is_empty(), |label| {
                        label.tooltip(move |window, cx| Tooltip::new(doc).build(window, cx))
                    }),
            )
            .child(h_flex().flex_1().min_w_0().child(self.control(field, cx)))
            .child(
                div()
                    .size_6()
                    .flex_none()
                    .when(can_key, |cell| cell.child(self.stopwatch(field, cx))),
            )
            .context_menu(move |menu, _, _| {
                menu.menu("Edit as Python", Box::new(Edit::Source(field)))
                    .menu_with_enable("Key at the playhead", Box::new(Edit::Key(field)), can_key)
                    .separator()
                    .menu("Reset", Box::new(Edit::Reset(field)))
            })
    }

    /// The diamond: filled where there is a key, lit where the field is animated.
    fn stopwatch(&self, field: Field, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let track = self.project.track_of(field).filter(|(_, track)| track.is_animated());
        let here =
            track.as_ref().is_some_and(|(_, track)| track.key_at(self.player.time).is_some());
        Button::new("key")
            .ghost()
            .xsmall()
            .icon(if here { IconName::DiamondMinus } else { IconName::DiamondPlus })
            .tooltip(if here { "Remove the key" } else { "Add a key at the playhead" })
            .text_color(if track.is_some() {
                cx.theme().yellow
            } else {
                cx.theme().muted_foreground
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.toggle_key(field, cx);
            }))
    }
}

/// The parameters of a record, one that takes many with each value it has.
fn arguments(at: usize, record: &Record<'_>) -> impl Iterator<Item = Line> + use<> {
    let given = record.items().take_while(|item| item.key.is_none()).count();
    let before = record.entry().map_or(0, |entry| entry.positional().saturating_sub(1));
    params(record).flat_map(move |param| {
        let many = if param.many { before..given.max(before) } else { 0..0 };
        let one =
            if param.many { Line::More(at, param) } else { Line::Field(Field::Arg(at, param)) };
        many.map(move |nth| Line::Field(Field::Item(at, nth, param))).chain(once(one))
    })
}
