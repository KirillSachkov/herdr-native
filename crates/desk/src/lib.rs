//! The window. [`Desk`] is all it knows, without a pixel; [`Model`] keeps it in
//! step with the engine; the rest draws it.

mod card;
mod composer;
mod desk;
mod find;
mod hints;
mod keys;
mod limits;
mod list;
pub mod menu;
mod model;
pub mod over;
mod projects;
mod rename;
mod seek;
mod shape;
mod sheet;
mod shell;
mod side;
mod tune;
mod walk;
mod words;

pub use composer::Composer;
pub use desk::*;
pub use keys::install as keys;
pub use list::{Keep, Line, Part};
pub use model::{Happened, Model, Open};
pub use shape::{Shape, ready};
pub use shell::{DRAWN, Quit, Shell};
