//! troupe-edit: the editing toolkit, inspired by FilmCraft (captions, colour
//! grading, edit lists) and PhotoCraft (deterministic image adjustments and
//! transforms).
//!
//! These are the operations that should not cost a model call: parsing and
//! writing captions, grading, cropping, resizing, rotating, adjusting,
//! trimming, probing and assembling an edit list.

pub mod caps;
pub mod enhance;
pub mod captions;
pub mod media;

use troupe_core::{Registry, Result};

/// Register every editing capability.
pub fn register(registry: &mut Registry) -> Result<()> {
    caps::register(registry)
}
