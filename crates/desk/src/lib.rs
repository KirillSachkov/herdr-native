//! The window. [`Desk`] is all it knows, without a pixel; [`Model`] keeps it in
//! step with the engine; the rest draws it.

mod card;
mod changes;
mod choices;
mod composer;
mod desk;
mod diffs;
mod files;
mod find;
mod hints;
mod jot;
mod keys;
mod limits;
mod list;
pub mod menu;
mod model;
mod notes;
mod offer;
pub mod over;
mod panel;
mod pasted;
mod projects;
mod rename;
mod seek;
mod shape;
mod sheet;
mod shell;
mod side;
mod start;
mod transfer;
mod tray;
mod tune;
mod walk;
mod words;
mod worktrees;

pub use composer::Composer;
pub use desk::*;
pub use files::Browser;
pub use keys::install as keys;
pub use list::{Keep, Line, Part};
pub use model::{Happened, Model, Open};
pub use notes::{Note, Notes};
pub use panel::{Panel, Tab};
pub use shape::{Shape, ready};
pub use shell::{DRAWN, Quit, Shell};
