//! troupe-media: generation and creative capabilities over OpenRouter.
//!
//! Text, images, asynchronous video, speech and the Higgsfield-style creative
//! tools (edit, remove background, upscale, angles, face swap, effects, audio)
//! are capabilities in the shared registry, so permissions, approvals, the
//! budget and the audit trail apply to them exactly as they do to everything
//! else.

pub mod caps;
pub mod creative;
pub mod provider;
pub mod models;
pub mod openrouter;

use troupe_core::{Registry, Result};

/// Register every media capability.
pub fn register(registry: &mut Registry) -> Result<()> {
    caps::register(registry)?;
    creative::register(registry)?;
    provider::register(registry)?;
    Ok(())
}
