//! The way to the engine for the window and every other program: where it is,
//! how it is started, and a connection that outlives it.

mod endpoint;
pub use endpoint::{Opening, connect, opening};
mod home;
mod keeper;
mod storage;
pub use storage::{create_private, replace_private};
pub mod place;

/// A fresh trial waits for the person to open history or limits before
/// running provider helpers. The launcher sets this only in the private home.
pub fn defer_probes() -> bool {
    std::env::var_os("HERDR_NATIVE_DEFER_PROBES").is_some_and(|s| s == "1")
}

pub use home::Home;
pub use keeper::{Client, Word, start_engine};
