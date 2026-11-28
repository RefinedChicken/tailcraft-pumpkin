//! Everything about the Tailcraft network helper process, independent of Pumpkin.

mod event;
mod target;

pub use event::{HelperEvent, parse_event};
pub use target::forward_target;
