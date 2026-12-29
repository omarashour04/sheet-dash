//! Reads a spreadsheet, works out what it holds and calculates its dashboard. No UI code.
//!
//! `query` is the one function that answers everything on screen. The app calls it natively and
//! the exported file calls it through WebAssembly, so the two cannot disagree.

pub mod custom;
pub mod dates;
pub mod export;
pub mod fmt;
mod insights;
pub mod lang;
pub mod model;
mod query;
pub mod theme;

pub use lang::{Lang, LangChoice, Speak};
pub use model::*;
pub use query::query;

#[cfg(feature = "read")]
mod analyze;
#[cfg(feature = "read")]
mod ask;
#[cfg(feature = "read")]
mod choose;
#[cfg(feature = "read")]
pub mod library;
#[cfg(feature = "read")]
mod link;
#[cfg(feature = "read")]
pub mod memory;
#[cfg(feature = "read")]
pub mod parse;
#[cfg(feature = "read")]
mod profile;
#[cfg(feature = "read")]
mod read;
#[cfg(feature = "read")]
mod shape;
#[cfg(feature = "read")]
mod table;

#[cfg(feature = "read")]
pub use analyze::{analyze, analyze_in, Analysis, Assumption, ColumnInfo, Fix, Options, TableInfo};
#[cfg(feature = "read")]
pub use ask::{Choice, Question};
#[cfg(feature = "read")]
pub use read::{open, Book, Error};
