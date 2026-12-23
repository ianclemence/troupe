//! The troupe desktop application.
//!
//! A native window (via tao + wry, i.e. the platform WebView: WebView2 on
//! Windows) that loads the same loopback web application the browser uses. It
//! starts the troupe server in-process on an OS-chosen loopback port (loopback only) and points
//! the window at it, so the desktop app is another view of the same capability
//! registry and holds no rules of its own.

// A release build has no console window on Windows; a debug build keeps one.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::sync::Arc;

use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::WindowBuilder;
use wry::WebViewBuilder;

use troupe_core::{Actor, Ctx, Paths, Registry, Settings, Store, Surface, TroupeError};

fn main() {
    if let Err(e) = run() {
        eprintln!("troupe-app: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), TroupeError> {
    // The same composition root the CLI uses: every capability, one registry.
    let paths = Paths::discover()?;
    let settings = Arc::new(Settings::load(&paths.settings_file()));
    let store = Arc::new(Store::open(&paths.db())?);
    let ctx = Ctx::new(store, Arc::new(paths), settings, Actor::human(Surface::Cli), Surface::Cli);
    // Same first-run seeding as the CLI: the shipped character packs, scripts
    // and config land in the troupe home if they are not there yet.
    let _ = troupe_packs::seed(&ctx);

    let mut registry = Registry::new();
    troupe_media::register(&mut registry)?;
    troupe_persona::register(&mut registry)?;
    troupe_mcp::register(&mut registry)?;
    troupe_skills::register(&mut registry)?;
    troupe_browser::register(&mut registry)?;
    troupe_projects::register(&mut registry)?;
    troupe_edit::register(&mut registry)?;
    troupe_packs::register(&mut registry)?;

    // Start the loopback server on an OS-chosen port.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| TroupeError::internal(e.to_string()))?;
    // The desktop window is this machine's own view: loopback only. LAN access is
    // `troupe web`, which binds all interfaces by default.
    let state = Arc::new(troupe_server::AppState::new(Arc::new(registry), ctx, 0).with_lan(false));
    let (bound, _handle) = runtime
        .block_on(troupe_server::serve(state, 0))
        .map_err(|e| TroupeError::internal(e.to_string()))?;
    let url = format!("http://{bound}/");

    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("troupe")
        .with_inner_size(LogicalSize::new(1360.0, 860.0))
        .build(&event_loop)
        .map_err(|e| TroupeError::internal(format!("cannot open window: {e}")))?;

    let _webview = WebViewBuilder::new()
        .with_url(&url)
        .build(&window)
        .map_err(|e| TroupeError::internal(format!("cannot start the web view: {e} (is WebView2 installed?)")))?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent { event: WindowEvent::CloseRequested, .. } = event {
            *control_flow = ControlFlow::Exit;
        }
    });
}
