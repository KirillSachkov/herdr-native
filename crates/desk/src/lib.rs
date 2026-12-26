//! The window. [`Desk`] is all it knows, without a pixel; [`Model`] keeps it in
//! step with the engine; the rest draws it.

mod card;
mod composer;
mod desk;
mod hints;
mod limits;
pub mod menu;
mod model;
mod over;
mod rename;
mod shell;
mod side;
mod walk;
mod words;

pub use composer::Composer;
pub use desk::*;
pub use model::{Happened, Model, Open};
pub use shell::{DRAWN, Quit, Shell, keys};
