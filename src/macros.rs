//! The macros of the editor.

/// A key held with the platform's command key: `chord!("s")` is `cmd-s` on a Mac, and `ctrl-s`
/// anywhere else.
macro_rules! chord {
    ($key:literal) => {
        if cfg!(target_os = "macos") { concat!("cmd-", $key) } else { concat!("ctrl-", $key) }
    };
}

pub(crate) use chord;
