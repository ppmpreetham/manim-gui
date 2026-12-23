//! The library: everything ManimGX has, to drag into the project or use with a double click.

use super::{
    Studio,
    glance::is_seen,
    goods::{Goods, Label},
    label::{Words, label},
};
use crate::config::ROW;
use gpui_kit::{
    AnyElement, ClickEvent, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled,
    assets::IconName,
    component::{
        ActiveTheme, Selectable, Sizable, StyledExt,
        button::{Button, ButtonVariants},
        h_flex,
        input::Input,
        tooltip::Tooltip,
        v_flex,
    },
    div,
    prelude::FluentBuilder,
    rgb, uniform_list,
};
use std::{iter::once, ops::Range};

/// The kinds the library is sorted into.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Shelf {
    Shapes,
    Animations,
    Methods,
    Scene,
    Easings,
    Colors,
    Values,
}

impl Shelf {
    pub const ALL: [(Self, IconName, &'static str); 7] = [
        (Self::Shapes, IconName::Shapes, "Shapes and text"),
        (Self::Animations, IconName::Sparkles, "Animations"),
        (Self::Methods, IconName::WandSparkles, "Methods of the layer"),
        (Self::Scene, IconName::Clapperboard, "Scene and camera"),
        (Self::Easings, IconName::Spline, "Easings"),
        (Self::Colors, IconName::Palette, "Colors"),
        (Self::Values, IconName::SquareFunction, "Functions and values"),
    ];
}

/// A row of the library.
enum Row {
    Heading(&'static str),
    Goods(usize, Goods),
}

impl Studio {
    pub(super) fn library(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let count = self.stock(&self.search.read(cx).value()).count();
        let rows = cx.processor(|this, range: Range<usize>, _, cx| {
            let query = this.search.read(cx).value();
            let rows = this.stock(&query).skip(range.start).take(range.len());
            rows.map(|row| this.stock_row(row, cx)).collect()
        });
        let tabs = Shelf::ALL.map(|(shelf, icon, name)| {
            Button::new(name)
                .ghost()
                .icon(icon)
                .tooltip(name)
                .selected(self.shelf == shelf)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.shelf = shelf;
                    cx.notify();
                }))
        });
        let quiet = cx.theme().muted_foreground;
        v_flex()
            .id("library")
            .relative()
            .size_full()
            .bg(cx.theme().sidebar)
            .child(
                v_flex()
                    .p_2()
                    .gap_2()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        Input::new(&self.search)
                            .small()
                            .focus_bordered(false)
                            .cleanable(true)
                            .prefix(IconName::Search),
                    )
                    .child(h_flex().justify_between().children(tabs)),
            )
            .child(uniform_list("stock", count, rows).flex_1())
            .when(count == 0, |panel| {
                let note = "ManimGX has nothing by that name.";
                panel.child(div().absolute().top_24().px_3().text_color(quiet).child(note))
            })
    }

    /// What the library lists, a heading before each section: the open shelf, or all of them
    /// while there is something to search for.
    fn stock(&self, query: &str) -> impl Iterator<Item = Row> {
        let layer = self.selected_layer();
        let class = layer.and_then(|at| self.project.record(at)?.entry());
        let mut section = "";
        let fits = move |goods: Goods| match goods {
            Goods::Entry(entry) if !entry.owner.is_empty() && goods.shelf() == Shelf::Methods => {
                class.is_none_or(|class| entry.is_of(class))
            }
            _ => true,
        };
        Goods::all()
            .enumerate()
            .filter(move |(_, goods)| {
                let listed = if query.is_empty() {
                    goods.shelf() == self.shelf
                } else {
                    goods.matches(query)
                };
                listed && fits(*goods)
            })
            .flat_map(move |(at, goods)| {
                let heading = (goods.section() != section).then(|| Row::Heading(goods.section()));
                section = goods.section();
                heading.into_iter().chain(once(Row::Goods(at, goods)))
            })
    }

    fn stock_row(&self, row: Row, cx: &mut Context<Self>) -> AnyElement {
        let line = h_flex().w_full().h(ROW).px_3().gap_2();
        let (at, goods) = match row {
            Row::Heading(name) => {
                let name = line
                    .text_xs()
                    .font_semibold()
                    .text_color(cx.theme().muted_foreground)
                    .child(label(Words(name)));
                return name.into_any_element();
            }
            Row::Goods(at, goods) => (at, goods),
        };
        let doc = goods.doc();
        let studio = cx.entity().downgrade();
        let icon = match goods {
            Goods::Color(swatch) => {
                div().size_4().rounded_sm().bg(rgb(swatch.rgb)).into_any_element()
            }
            _ => icon(goods.shelf()).into_any_element(),
        };
        line.id(("goods", at))
            .cursor_grab()
            .hover(|style| style.bg(cx.theme().list_hover))
            .active(|style| style.bg(cx.theme().list_active))
            .child(div().text_color(cx.theme().muted_foreground).child(icon))
            .child(div().truncate().child(goods.name()))
            .tooltip(move |window, cx| {
                let entry = if let Goods::Entry(entry) = goods { Some(entry) } else { None };
                let seen = entry.filter(|entry| is_seen(entry));
                seen.and_then(|entry| {
                    studio.update(cx, |this, cx| this.glance(entry, window, cx)).ok()
                })
                .unwrap_or_else(|| Tooltip::new(doc).build(window, cx))
            })
            .on_drag(goods, Label::of)
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.click_count() == 2 {
                    this.use_goods(goods, window, cx);
                }
            }))
            .into_any_element()
    }
}

fn icon(shelf: Shelf) -> IconName {
    let of = Shelf::ALL.into_iter().find(|(own, ..)| *own == shelf);
    of.map_or(IconName::Shapes, |(_, icon, _)| icon)
}
