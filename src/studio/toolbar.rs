//! The title bar with its menus, and the status bar.

use super::{
    Selection, Studio,
    commands::{
        Appearance, Backward, CancelExport, Compact, Delete, Duplicate, ExportVideo, Find, Forward,
        Hide, Import, New, Open, Redo, Restart, Save, SaveAs, TrimEnd, TrimStart, Undo,
    },
    label::label,
    player::Engine,
};
use gpui_kit::{
    Action, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window,
    assets::IconName,
    component::{
        ActiveTheme, Disableable, Sizable, TitleBar,
        button::{Button, ButtonVariants},
        h_flex,
        menu::DropdownMenu,
        spinner::Spinner,
        tooltip::Tooltip,
    },
    div,
    prelude::FluentBuilder,
};
use std::path::Path;

/// A quiet button that does an action, with its key in its tooltip.
pub(super) fn command<A: Action + Default>(
    id: &'static str,
    icon: IconName,
    tip: &'static str,
) -> Button {
    Button::new(id)
        .ghost()
        .icon(icon)
        .tooltip_with_action(tip, &A::default(), Some("Studio"))
        .on_click(move |_, window, cx| window.dispatch_action(Box::new(A::default()), cx))
}

impl Studio {
    pub(super) fn title_bar(&self, _: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let name = self.path.as_deref().and_then(Path::file_name);
        let name = name.map_or("Untitled".into(), |name| name.to_string_lossy());
        let mark = if self.is_unsaved() { " •" } else { "" };
        let title = label(format_args!("{name}{mark}"));
        let menus = h_flex()
            .gap_1()
            .child(Button::new("file").ghost().small().label("File").dropdown_menu(|menu, _, _| {
                menu.menu("New", Box::new(New))
                    .menu("Open…", Box::new(Open))
                    .separator()
                    .menu("Save", Box::new(Save))
                    .menu("Save as…", Box::new(SaveAs))
                    .separator()
                    .menu("Import a picture or sound…", Box::new(Import))
                    .menu("Export video…", Box::new(ExportVideo))
            }))
            .child(Button::new("edit").ghost().small().label("Edit").dropdown_menu(|menu, _, _| {
                menu.menu("Undo", Box::new(Undo))
                    .menu("Redo", Box::new(Redo))
                    .separator()
                    .menu("Duplicate", Box::new(Duplicate))
                    .menu("Delete", Box::new(Delete))
                    .menu("Show or hide", Box::new(Hide))
                    .separator()
                    .menu("Bring forward", Box::new(Forward))
                    .menu("Send backward", Box::new(Backward))
                    .separator()
                    .menu("Trim start to the playhead", Box::new(TrimStart))
                    .menu("Trim end to the playhead", Box::new(TrimEnd))
            }))
            .child(Button::new("view").ghost().small().label("View").dropdown_menu(|menu, _, _| {
                menu.menu("Search the library", Box::new(Find))
                    .menu("Only the selected layer's clips", Box::new(Compact))
                    .menu("Light or dark", Box::new(Appearance))
                    .separator()
                    .menu("Restart ManimGX", Box::new(Restart))
            }))
            .child(
                command::<Undo>("undo", IconName::Undo2, "Undo")
                    .small()
                    .disabled(!self.project.can_undo()),
            )
            .child(
                command::<Redo>("redo", IconName::Redo2, "Redo")
                    .small()
                    .disabled(!self.project.can_redo()),
            );
        let export = Button::new("export").small().primary().icon(IconName::Clapperboard);
        TitleBar::new().child(
            h_flex()
                .w_full()
                .pr_2()
                .justify_between()
                .child(menus)
                .child(div().text_color(cx.theme().muted_foreground).child(title))
                .child(match &self.export {
                    Some(export_) => export
                        .label(label(format_args!("Cancel {:.0}%", export_.progress * 100.)))
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(CancelExport), cx)
                        }),
                    None => export.label("Export").on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(ExportVideo), cx)
                    }),
                }),
        )
    }

    /// How the engine is, or what in the project it cannot run.
    pub(super) fn status_bar(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let quiet = cx.theme().muted_foreground;
        let state = match (&self.player.engine, &self.player.fault) {
            (Engine::Booting(_), _) => "Starting ManimGX…".into(),
            (Engine::Gone, _) => "ManimGX is not running. Restart it from the View menu.".into(),
            (Engine::Live(_), Some(fault)) => {
                label(format_args!("Line {}: {}", fault.line, fault.message))
            }
            (Engine::Live(_), None) => {
                let silence = self.player.silence.as_ref();
                silence.map_or("Ready".into(), |why| label(format_args!("No sound: {why}")))
            }
        };
        let failed = self.player.fault.is_some() || matches!(self.player.engine, Engine::Gone);
        let faulty = self.faulty();
        let layers = self.project.layers().count();
        h_flex()
            .h_7()
            .px_3()
            .gap_2()
            .flex_none()
            .text_xs()
            .border_t_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().status_bar)
            .when(matches!(self.player.engine, Engine::Booting(_)), |bar| {
                bar.child(Spinner::new().xsmall())
            })
            .child(
                div()
                    .id("state")
                    .flex_1()
                    .truncate()
                    .text_color(if failed { cx.theme().danger } else { quiet })
                    .child(SharedString::new(&*state))
                    .when(failed, |text| {
                        text.tooltip(move |window, cx| {
                            Tooltip::new(SharedString::new(&*state)).build(window, cx)
                        })
                    })
                    .when_some(faulty, |text, at| {
                        text.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                            this.select(Selection::Record(at), cx);
                        }))
                    }),
            )
            .child(div().text_color(quiet).child(label(format_args!(
                "{} layer{} · {} × {}",
                layers,
                if layers == 1 { "" } else { "s" },
                self.project.setting("m.config.pixel_width"),
                self.project.setting("m.config.pixel_height"),
            ))))
    }

    /// The record the engine could not run.
    pub(super) fn faulty(&self) -> Option<usize> {
        self.project.on_line(self.player.fault.as_ref()?.line)
    }
}
