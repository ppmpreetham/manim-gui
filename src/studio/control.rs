//! The controls of fields: a number to drag, a switch, a menu, or the source to type.

use super::{
    Studio,
    commands::Edit,
    gesture::{Gesture, unseen},
    label::label,
};
use crate::{
    catalog::{COLORS, EASINGS, Role, Type, bare, shelf},
    project::{Field, HOLD, KeyPart, Project, Value, unquoted},
};
use gpui_kit::{
    AnyElement, Context, Div, ElementId, InteractiveElement, IntoElement, ParentElement,
    SharedString, Stateful, StatefulInteractiveElement, Styled,
    assets::IconName,
    component::{
        ActiveTheme, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::Input,
        menu::{DropdownMenu, PopupMenu},
        switch::Switch,
    },
    div,
    prelude::FluentBuilder,
    rgb, white,
};

/// What a control says of a value that ManimGX chooses.
const AUTO: &str = "auto";

/// A field, or one number of its point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Slot {
    pub field: Field,
    pub axis: Option<usize>,
}

impl From<Field> for Slot {
    fn from(field: Field) -> Self {
        Self { field, axis: None }
    }
}

impl Slot {
    /// How much a pixel of dragging changes a number.
    pub fn pace(self, kind: &Type, from: f32) -> f32 {
        match kind {
            Type::Angle => 0.5,
            _ if from.abs() < 1. => 0.01,
            _ => 10_f32.powi(from.abs().log10() as i32 - 2),
        }
    }

    /// The value of the whole field with a number of it put in.
    pub fn put(self, project: &Project, time: f32, number: Value<'static>) -> Value<'static> {
        let Some(axis) = self.axis else { return number };
        let mut point = match project.read(self.field, time) {
            Value::Point(point) => point,
            _ => [0.; 3],
        };
        point[axis] = number.number().unwrap_or(point[axis]);
        Value::Point(point)
    }
}

impl Studio {
    /// The control of a field, in whichever way its value can be changed most directly.
    pub(super) fn control(&self, field: Field, cx: &mut Context<Self>) -> AnyElement {
        let whole = Slot::from(field);
        if self.is_typing(field) {
            return Input::new(&self.input).xsmall().into_any_element();
        }
        let kind = self.project.kind_of(field);
        let value = self.project.read(field, self.player.time);
        let auto = *kind != Type::Object
            && matches!(field.param().default, "" | HOLD)
            && self.project.given(field, self.player.time).is_none();
        let shown = if auto { AUTO.into() } else { label(value) };
        match (kind, value) {
            (Type::Bool, Value::Code("True" | "False")) => Switch::new("switch")
                .small()
                .checked(value == Value::Code("True"))
                .on_change(cx.listener(move |this, on: &bool, _, cx| {
                    this.write(field, if *on { "True" } else { "False" }, cx);
                }))
                .into_any_element(),
            (Type::Color, _) => self.color(field, value, &shown).into_any_element(),
            (_, Value::Point(_)) if auto => self.text(whole, Value::Code(AUTO), cx),
            (_, Value::Point(point)) => h_flex()
                .w_full()
                .gap_1()
                .children(point.into_iter().enumerate().map(|(axis, number)| {
                    let number = Value::Number(number);
                    let shown = label(number);
                    self.number(Slot { field, axis: Some(axis) }, number, shown, cx)
                }))
                .into_any_element(),
            (_, Value::Number(_) | Value::Whole(_)) => self.number(whole, value, shown, cx),
            (Type::Choice(_) | Type::Easing | Type::Object, _) => {
                self.menu(field, &shown, cx).into_any_element()
            }
            (Type::File, _) => h_flex()
                .w_full()
                .gap_1()
                .child(self.text(whole, value, cx))
                .child(
                    Button::new("browse")
                        .ghost()
                        .xsmall()
                        .icon(IconName::FolderOpen)
                        .tooltip("Choose a file")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.browse(Some(field), window, cx);
                        })),
                )
                .into_any_element(),
            _ => self.text(whole, value, cx),
        }
    }

    /// A number: dragged sideways to change it, clicked to type it.
    fn number(
        &self,
        slot: Slot,
        value: Value<'_>,
        shown: SharedString,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.editing.is_some_and(|editing| editing.slot == slot) {
            return Input::new(&self.input).xsmall().into_any_element();
        }
        let from = value.number().unwrap_or_default();
        self.cell(slot.axis.unwrap_or_default(), shown, cx)
            .cursor_ew_resize()
            .text_color(cx.theme().blue)
            .on_drag(Gesture::Scrub(slot, from), unseen)
            .on_click(
                cx.listener(move |this, _, window, cx| this.start_typing(slot, false, window, cx)),
            )
            .into_any_element()
    }

    /// A value as it is written, clicked to type it.
    fn text(&self, slot: Slot, value: Value<'_>, cx: &mut Context<Self>) -> AnyElement {
        let shown = match value {
            Value::Code(source) => {
                Value::Code(unquoted(source).filter(|text| !text.is_empty()).unwrap_or(source))
            }
            other => other,
        };
        self.cell(0, label(shown), cx)
            .cursor_text()
            .on_click(
                cx.listener(move |this, _, window, cx| this.start_typing(slot, false, window, cx)),
            )
            .into_any_element()
    }

    fn cell(
        &self,
        id: impl Into<ElementId>,
        shown: SharedString,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id(id.into())
            .flex_1()
            .min_w_0()
            .px_1()
            .py_1()
            .rounded(cx.theme().radius)
            .truncate()
            .hover(|style| style.bg(cx.theme().accent))
            .active(|style| style.bg(cx.theme().secondary_active))
            .child(shown)
    }

    /// A color: its swatch, over a menu of those that have a name.
    fn color(&self, field: Field, value: Value<'_>, shown: &str) -> impl IntoElement + use<> {
        let filled = match value {
            Value::Color(color) if shown != AUTO => Some(rgb(color)),
            _ => None,
        };
        let shown = SharedString::new(bare(shown).trim_matches('"'));
        Button::new("color")
            .ghost()
            .xsmall()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .size_4()
                            .rounded_sm()
                            .border_1()
                            .border_color(white().opacity(0.2))
                            .when_some(filled, |swatch, color| swatch.bg(color)),
                    )
                    .child(shown),
            )
            .dropdown_menu(move |menu, _, _| {
                let menu = typed(menu, field).scrollable(true);
                COLORS.iter().fold(menu, |menu, swatch| {
                    let source = SharedString::new_static(swatch.source);
                    menu.menu_element(Box::new(Edit::Write(field, source)), move |_, _| {
                        h_flex()
                            .gap_2()
                            .child(div().size_4().rounded_sm().bg(rgb(swatch.rgb)))
                            .child(bare(swatch.source))
                    })
                })
            })
    }

    /// A value out of a list, or one that is typed.
    fn menu(&self, field: Field, source: &str, cx: &Context<Self>) -> impl IntoElement + use<> {
        let shown = bare(source).trim_matches('"');
        let shown = if source == HOLD && is_ease(field) { "hold" } else { shown };
        let kind = self.project.kind_of(field);
        let studio = cx.entity();
        Button::new("menu")
            .ghost()
            .xsmall()
            .label(SharedString::new(shown))
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, cx| {
                let item = |menu: PopupMenu, label: &str, source: SharedString| {
                    menu.menu(SharedString::new(label), Box::new(Edit::Write(field, source)))
                };
                let menu = typed(menu, field).scrollable(true);
                match kind {
                    Type::Choice(choices) => choices.iter().fold(menu, |menu, choice| {
                        item(menu, choice.trim_matches('"'), SharedString::new_static(choice))
                    }),
                    Type::Easing => EASINGS.iter().fold(
                        if is_ease(field) { item(menu, "hold", HOLD.into()) } else { menu },
                        |menu, curve| item(menu, bare(curve.source), curve.source.into()),
                    ),
                    _ if field == Field::Scene => shelf()
                        .filter(|entry| entry.role == Role::Scene)
                        .fold(menu, |menu, entry| item(menu, entry.name, entry.name.into())),
                    _ => {
                        // a layer finds only those made before it
                        let own = maker(field).unwrap_or(usize::MAX);
                        let layers = studio.read(cx).project.layers();
                        layers.take_while(|(at, _)| *at < own).fold(
                            item(menu, "None", HOLD.into()),
                            |menu, (_, layer)| {
                                item(menu, layer.name, SharedString::new(layer.name))
                            },
                        )
                    }
                }
            })
    }
}

/// The record a field is a part of, if what it names must be made before it.
const fn maker(field: Field) -> Option<usize> {
    match field {
        Field::Parent(at) | Field::Arg(at, _) | Field::Item(at, ..) => Some(at),
        _ => None,
    }
}

/// Begins a menu with the way to a value it does not list.
fn typed(menu: PopupMenu, field: Field) -> PopupMenu {
    menu.menu("Type a value…", Box::new(Edit::Source(field))).separator()
}

const fn is_ease(field: Field) -> bool {
    matches!(field, Field::Key(_, _, KeyPart::Ease))
}
