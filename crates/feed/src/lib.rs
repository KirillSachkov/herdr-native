//! The feed of a conversation. [`Blocks`] cuts growing Markdown into blocks,
//! [`Rows`] lays a conversation out as rows, [`Feed`] draws those on screen.
//!
//! A row is one block of Markdown, a piece of a long code block, or one step of
//! an agent, never a whole answer: only what is on screen is parsed and laid
//! out, so an answer costs the same at its first word and at its last.

mod blocks;
mod rows;
mod view;

pub use blocks::Blocks;
pub use rows::{Change, Row, Rows};
pub use view::Feed;
