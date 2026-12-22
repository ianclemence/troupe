//! The composition root: there is one way to assemble troupe.
//!
//! Resolve the layout, open the store, create the registry and register every
//! capability against it. The CLI, the web server, the TUI, the desktop window
//! and the MCP server all call this, so they cannot end up talking to different
//! registries.

use std::sync::Arc;

use troupe_core::{Actor, Ctx, Paths, Registry, Settings, Store, Surface, TroupeError};

/// Build the context and a registry with every capability registered.
pub fn build() -> Result<(Ctx, Registry), TroupeError> {
    let paths = Paths::discover()?;
    let settings = Arc::new(Settings::load(&paths.settings_file()));
    let store = Arc::new(Store::open(&paths.db())?);
    build_with(store, Arc::new(paths), settings)
}

/// Build around store/paths/settings the caller already opened. The CLI
/// opens them once per invocation; re-opening per command branch doubled
/// SQLite opens, settings loads and pack seeding on every run.
pub fn build_with(store: Arc<Store>, paths: Arc<Paths>, settings: Arc<Settings>) -> Result<(Ctx, Registry), TroupeError> {
    let ctx = Ctx::new(store, paths, settings, Actor::human(Surface::Cli), Surface::Cli);
    // Make a fresh home usable out of the box: write the shipped character
    // packs, scripts and config when they are not there yet (never overwrites).
    let _ = troupe_packs::seed(&ctx);

    let mut registry = Registry::new();
    register_all(&mut registry)?;
    Ok((ctx, registry))
}

/// Register every capability. This is the one list; every surface uses it.
pub fn register_all(registry: &mut Registry) -> Result<(), TroupeError> {
    troupe_media::register(registry)?;
    troupe_persona::register(registry)?;
    troupe_mcp::register(registry)?;
    troupe_skills::register(registry)?;
    troupe_browser::register(registry)?;
    troupe_projects::register(registry)?;
    troupe_edit::register(registry)?;
    troupe_packs::register(registry)?;
    Ok(())
}
