//! Shared Russian interface strings adapted from KirillSachkov/herdr-kit,
//! herdr/mods/kit/ru.js at 6f433932c2d0e624bbadc47a94ca67204d129419,
//! MIT (THIRD-PARTY-NOTICES). The native controls keep each translation
//! beside its English text.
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
mod give;
mod guest;
mod hints;
mod launch;
pub use guest::{AgentTerminal, Console, Guest, Launch, Mount, Visit, guests};
pub use launch::{Host, launch};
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
mod phone;
mod pill;
mod profile;
mod projects;
pub use profile::{preferences, prepare_profile, prepare_with_projects};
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
pub use files::{Browser, time_file_work};
pub use keys::install as keys;
pub use list::{Keep, Line, Part};
pub use model::{Happened, Model, Open, ReturnConsole, TerminalAgent};
pub use notes::{Note, Notes};
pub use panel::{Panel, Tab};
pub use shape::{Shape, ready};
pub use shell::{DRAWN, NextThread, PreviousThread, Quit, Shell};
pub use talk::{Status as AgentStatus, TerminalProbe};
