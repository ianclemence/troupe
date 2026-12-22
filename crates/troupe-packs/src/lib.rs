//! troupe-packs: the character-agnostic mini studio.
//!
//! Three decoupled layers:
//! - **character packs** (`characters/<id>/character.json` + `refs/`): who the
//!   creator is and where they are seen;
//! - **content packs** (`content/<character>/<clip>.json`): what is said, in
//!   beats that name a `character_id`, a `look_id` and a `promo_feature`;
//! - **the shared engine** in this crate: identity resolution, the config-driven
//!   provider router, beat assembly, QA and the cost ledger.
//!
//! Nothing in code names a creator: Margo is only the first pack shipped under
//! `characters/margo`. Onboarding another creator is a folder + JSON + refs.

pub mod assemble;
pub mod beatapi;
pub mod caps;
pub mod cost;
pub mod identity;
pub mod models;
pub mod pack;
pub mod qa;
pub mod render;
pub mod router;
pub mod templates;

use troupe_core::{Registry, Result};

/// Register every cast, script and beat capability.
pub fn register(registry: &mut Registry) -> Result<()> {
    caps::register(registry)?;
    templates::register(registry)
}

/// Seed the built-in character packs, scripts and config into the troupe home
/// if they are not there yet. Safe to call on every start: existing files are
/// never overwritten.
pub fn seed(ctx: &troupe_core::Ctx) -> Result<usize> {
    pack::seed_builtins(&ctx.paths.root)
}
