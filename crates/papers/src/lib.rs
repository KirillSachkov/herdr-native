//! Files as the window shows them, without the window: what a folder holds,
//! a text with the rules of saving it. All of it reads the disk, so none of it
//! is for the thread that draws.

pub mod disk;

pub use disk::{Entry, Found, NotSaved, Stamp, Text, folder, read, save, stands};
