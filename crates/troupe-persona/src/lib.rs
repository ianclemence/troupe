//! troupe-persona: influencer personas, the UGC-reel studio preset, rendering,
//! hook variants and social publishing.

pub mod hooks;
pub mod persona;
pub mod render;
pub mod social;
pub mod studio;

pub use hooks::register as register_hooks;
pub use persona::register as register_personas;
pub use render::register as register_render;
pub use social::register as register_social;
pub use studio::register as register_studio;

use troupe_core::{Registry, Result};

/// Register every persona and studio capability.
pub fn register(registry: &mut Registry) -> Result<()> {
    register_personas(registry)?;
    register_studio(registry)?;
    register_render(registry)?;
    register_hooks(registry)?;
    register_social(registry)?;
    Ok(())
}
