//! The way to the engine for the window and every other program: where it is,
//! how it is started, and a connection that outlives it.

mod home;
mod keeper;
mod storage;
pub use storage::{create_private, replace_private};
pub mod place;

pub use home::Home;
pub use keeper::{Client, Word, start_engine};
