//! Search everywhere: every name under Home and on plugged-in drives, held in
//! memory and matched as the user types (DESIGN §6.31).
//!
//! - [`places`] decides what "everywhere" is. It never includes the network.
//! - [`index`] reads names, and later re-reads only folders that changed.
//! - [`matching`] ranks them, forgiving typing mistakes.
//!
//! Nothing is read until a search box opens, and nothing is written to disk.

pub mod index;
pub mod matching;
pub mod places;

pub use index::{Index, Snapshot};
pub use matching::{Favour, Found, Hit, Keep, Query};
pub use places::Root;
