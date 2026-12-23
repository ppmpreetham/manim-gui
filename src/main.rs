//! Manim GUI: a motion editor for ManimGX, whose projects are ManimGX scenes.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod catalog;
mod color;
mod config;
mod engine;
mod macros;
mod project;
mod sound;
mod studio;

use gpui_kit::{
    AppContext, TaskExt, application,
    assets::AllAssets,
    component::{Theme, ThemeMode, TitleBar},
    open_window,
};
use std::env::args_os;
use studio::{Studio, bind_keys};

fn main() {
    let file = args_os().nth(1).map(Into::into);
    application().with_assets(AllAssets).run(|cx| {
        gpui_kit::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        bind_keys(cx);
        open_window(TitleBar::window_options(), cx, |window, cx| {
            cx.new(|cx| Studio::new(file, window, cx))
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
