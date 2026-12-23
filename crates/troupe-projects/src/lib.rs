//! troupe-projects: the production hierarchy (project → episode → scene → shot)
//! and the series / microdrama pipeline.
//!
//! A **project** is a long-running production: a campaign, a series, a
//! microdrama. An **episode** is one deliverable (an episode of a series, or a
//! single reel). A **scene** is a location/time/action unit with dialogue and a
//! cast persona. A **shot** is one generated clip or still for a scene.

use troupe_core::{Registry, Result};

pub mod automation;
pub mod caps;
pub mod series;
pub mod team;

pub use caps::register as register_caps;
pub use series::register as register_series;
pub use team::register as register_team;

/// Register every project and series capability.
pub fn register(registry: &mut Registry) -> Result<()> {
    register_caps(registry)?;
    register_series(registry)?;
    register_team(registry)?;
    automation::register(registry)?;
    Ok(())
}
