//! The files of the checkout beside the conversation: a tree with a search, and
//! an open file that can be read, edited and commented on.

mod doc;
mod edits;
mod paint;
mod paper;
mod tree;
mod view;

use crate::panel::Tab;
pub use view::{FilesView, keys};

/// A line of the tree, and the width of the tree beside an open file.
const ROW: f32 = 27.;
const NAMES: f32 = 270.;

/// A file or a folder to be shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    /// In the checkout, or its whole path.
    pub path: String,
    /// Lines from 1, both ends included.
    pub lines: Option<(u32, u32)>,
    /// Where “back” leads.
    pub from: Option<Tab>,
}
