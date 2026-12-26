//! The way to the engine for the window and every other program: where it is,
//! how it is started, and a connection that outlives it.

mod home;
mod keeper;
pub mod place;

pub use home::Home;
pub use keeper::{Client, Word, start_engine};
