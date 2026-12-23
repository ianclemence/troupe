//! troupe-core: the capability registry, dispatcher, approvals, runs and audit.
//!
//! Everything troupe can do is a [`Capability`] declared once. The dispatcher
//! is the only path to a side effect, and the CLI and the MCP server are views
//! of the same registry, so they cannot disagree about what is possible or who
//! may do it.

pub mod capability;
pub mod automation;
pub mod config;
pub mod core_ctx;
pub mod error;
pub mod paths;
pub mod registry;
pub mod schema;
pub mod store;

pub use capability::{
    Actor, Approval, Capability, Effect, InvokeRequest, InvokeResult, Outcome, Plan, Surface, Tier,
};
pub use config::Settings;
pub use core_ctx::{schema_of, Ctx};
pub use error::{Result, TroupeError};
pub use paths::Paths;
pub use registry::Registry;
pub use store::{now, ApprovalRow, AuditRecord, RunRow, SpendRow, Store};
