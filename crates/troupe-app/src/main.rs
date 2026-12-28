//! The troupe desktop application.
//!
//! A native window (via tao + wry, i.e. the platform WebView: WebView2 on
//! Windows) that loads the same loopback web application the browser uses. It
//! starts the troupe server in-process on an OS-chosen loopback port (loopback only) and points
//! the window at it, so the desktop app is another view of the same capability
//! registry and holds no rules of its own.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;

use tao::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use tao::event::{ElementState, Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::keyboard::{KeyCode, ModifiersState};
use tao::window::WindowBuilder;
use wry::WebViewBuilder;

use troupe_core::{Actor, Ctx, Paths, Registry, Settings, Store, Surface, TroupeError};

/// Smallest size the web layout stays usable at (the phone layout takes over
/// below the sidebar breakpoint, but a window this small is a mistake).
const MIN_W: f64 = 960.0;
const MIN_H: f64 = 620.0;
/// Loopback port held by the one running desktop window. Binding it is the
/// single-instance lock: the OS releases it when the process exits, however it
/// ends, so there is no stale lock file to clean up.
const INSTANCE_PORT: u16 = 43179;

#[cfg(target_os = "windows")]
fn logical_icon_size(metric: windows::Win32::UI::WindowsAndMessaging::SYSTEM_METRICS_INDEX, dpi: u32) -> i32 {
    use windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics;

    let logical = unsafe { GetSystemMetrics(metric) }.max(0);
    let dpi = if dpi == 0 { 96 } else { dpi as i32 };
    (logical * dpi + 48) / 96
}

fn main() {
    if let Err(e) = run() {
        eprintln!("troupe-app: {e}");
        std::process::exit(1);
    }
}

/// Windows loads its window icons from the camera icon embedded in the executable.
/// Other platforms keep their native window icons.
#[cfg(target_os = "windows")]
fn configure_window_icon(builder: WindowBuilder) -> WindowBuilder {
    use tao::platform::windows::WindowBuilderExtWindows;
    // Request the icon slot at its real size instead of resampling a single
    // RGBA bitmap. Tao only sets the small slot for its generic window icon.
    builder.with_taskbar_icon(None)
}

#[cfg(target_os = "windows")]
fn refresh_window_icons(window: &tao::window::Window) {
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::Foundation::WPARAM;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::{
        LoadImageW, SendMessageW, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_LOADFROMFILE, SM_CXICON,
        SM_CXSMICON, SM_CYICON, SM_CYSMICON, WM_SETICON,
    };

    // Ship the sized icon next to the desktop executable. Passing an HICON makes
    // the title bar and taskbar show the camera even when Windows does not
    // inherit a resource icon for a Tao window created by WebView2.
    let icon = std::env::current_exe().ok().and_then(|path| {
        let path = path.with_file_name("troupe.ico");
        let wide: Vec<u16> = path.to_string_lossy().encode_utf16().chain(Some(0)).collect();
        Some((path, wide))
    });
    let Some((_, wide)) = icon else { return; };
    let hwnd = windows::Win32::Foundation::HWND(window.hwnd() as _);
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    for (slot, width, height) in [(ICON_SMALL, SM_CXSMICON, SM_CYSMICON), (ICON_BIG, SM_CXICON, SM_CYICON)] {
        let (cx, cy) = (logical_icon_size(width, dpi), logical_icon_size(height, dpi));
        if cx == 0 || cy == 0 {
            continue;
        }
        if let Ok(handle) = unsafe {
            LoadImageW(None, windows::core::PCWSTR(wide.as_ptr()), IMAGE_ICON, cx, cy, LR_LOADFROMFILE)
        } {
            // The window owns its HICON after WM_SETICON. Do not destroy it,
            // including after replacing an icon on a later DPI change.
            unsafe { SendMessageW(hwnd, WM_SETICON, Some(WPARAM(slot as _)), Some(windows::Win32::Foundation::LPARAM(handle.0 as _))) };
        }
    }
}

fn window_state_path(root: &std::path::Path) -> PathBuf {
    root.join("window-state.json")
}

fn load_window_state(root: &std::path::Path) -> Option<(f64, f64, Option<i32>, Option<i32>, f64)> {
    let text = std::fs::read_to_string(window_state_path(root)).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let w = v.get("width")?.as_f64().filter(|w| *w >= MIN_W)?;
    let h = v.get("height")?.as_f64().filter(|h| *h >= MIN_H)?;
    let x = v.get("x").and_then(|x| x.as_i64()).map(|x| x as i32);
    let y = v.get("y").and_then(|y| y.as_i64()).map(|y| y as i32);
    let zoom = v.get("zoom").and_then(|z| z.as_f64()).filter(|z| (0.5..=2.0).contains(z)).unwrap_or(1.0);
    Some((w, h, x, y, zoom))
}

fn save_window_state(root: &std::path::Path, size: PhysicalSize<u32>, pos: Option<PhysicalPosition<i32>>, zoom: f64) {
    let mut v = serde_json::json!({"width": size.width, "height": size.height, "zoom": zoom});
    if let Some(p) = pos {
        v["x"] = serde_json::json!(p.x);
        v["y"] = serde_json::json!(p.y);
    }
    let _ = std::fs::write(window_state_path(root), v.to_string());
}

/// Best-effort native message box for fatal startup errors, so a failure
/// (usually a missing platform web view) is visible to someone who launched
/// the app by double-clicking, not only in a terminal nobody can see.
fn notify_error(title: &str, message: &str) {
    #[cfg(target_os = "macos")]
    {
        let esc = |t: &str| t.replace('\\', "\\\\").replace('"', "\\\"");
        let _ = std::process::Command::new("osascript")
            .args(["-e", &format!("display dialog \"{}\" with title \"{}\" buttons {{\"OK\"}} default button \"OK\"", esc(message), esc(title))])
            .status();
    }
    #[cfg(target_os = "windows")]
    {
        let esc = |t: &str| t.replace('\'', "''");
        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &format!(
                "Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.MessageBox]::Show('{}','{}') | Out-Null",
                esc(message), esc(title)
            )])
            .status();
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        let shown = std::process::Command::new("zenity")
            .args(["--error", "--title", title, "--text", message])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !shown {
            let _ = std::process::Command::new("kdialog").args(["--error", message, "--title", title]).status();
        }
    }
}

fn run() -> Result<(), TroupeError> {
    // One desktop window per machine: hold a loopback port for the lifetime of
    // the process. A second launch finds it taken and says so instead of
    // opening a competing window on the same store.
    let _instance_lock = match TcpListener::bind(("127.0.0.1", INSTANCE_PORT)) {
        Ok(l) => l,
        Err(_) => {
            notify_error("troupe", "troupe is already open. Look for its window, or quit it and start again.");
            return Ok(());
        }
    };

    // The same composition root the CLI uses: every capability, one registry.
    let paths = Paths::discover()?;
    let settings = Arc::new(Settings::load(&paths.settings_file()));
    let store = Arc::new(Store::open(&paths.db())?);
    let ctx = Ctx::new(store, Arc::new(paths.clone()), settings, Actor::human(Surface::Desktop), Surface::Desktop);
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
    let state = Arc::new(troupe_server::AppState::new(Arc::new(registry), ctx.clone(), 0).with_lan(false));
    let (bound, _handle) = runtime
        .block_on(troupe_server::serve(state, 0))
        .map_err(|e| TroupeError::internal(e.to_string()))?;
    let url = format!("http://{bound}/");

    let (saved_w, saved_h, saved_x, saved_y, mut zoom) = load_window_state(&paths.root)
        .unwrap_or((1360.0, 860.0, None, None, 1.0));

    let event_loop = EventLoop::new();
    let builder = WindowBuilder::new()
        .with_title("troupe")
        .with_inner_size(LogicalSize::new(saved_w.max(MIN_W), saved_h.max(MIN_H)))
        .with_min_inner_size(LogicalSize::new(MIN_W, MIN_H));
    #[cfg(target_os = "windows")]
    let builder = configure_window_icon(builder);
    let builder = if let (Some(x), Some(y)) = (saved_x, saved_y) {
        builder.with_position(PhysicalPosition::new(x, y))
    } else {
        builder
    };
    let window = match builder.build(&event_loop) {
        Ok(w) => w,
        Err(e) => {
            notify_error("troupe", &format!("Couldn't open a window: {e}"));
            return Err(TroupeError::internal(format!("cannot open window: {e}")));
        }
    };

    let mut webview_builder = WebViewBuilder::new().with_url(&url);
    #[cfg(any(debug_assertions, not(target_os = "macos")))]
    {
        webview_builder = webview_builder.with_devtools(true);
    }
    let webview = match webview_builder.build(&window) {
        Ok(v) => v,
        Err(e) => {
            let msg = format!("Couldn't start the built-in web view: {e}. On Windows, install the Microsoft Edge WebView2 runtime, then start troupe again.");
            notify_error("troupe", &msg);
            return Err(TroupeError::internal(msg));
        }
    };
    if (zoom - 1.0).abs() > f64::EPSILON {
        let _ = webview.zoom(zoom);
    }

    let root = paths.root.clone();
    let mut modifiers = ModifiersState::empty();
    let mut last_pos: Option<PhysicalPosition<i32>> = match (saved_x, saved_y) {
        (Some(x), Some(y)) => Some(PhysicalPosition::new(x, y)),
        _ => None,
    };
    #[cfg(any(debug_assertions, not(target_os = "macos")))]
    let mut devtools_open = false;

    #[cfg(target_os = "windows")]
    refresh_window_icons(&window);

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        let save = |window: &tao::window::Window, zoom: f64| {
            save_window_state(&root, window.inner_size(), window.outer_position().ok(), zoom);
        };
        match event {
            #[cfg(target_os = "windows")]
            Event::WindowEvent { event: WindowEvent::ScaleFactorChanged { .. }, .. } => {
                refresh_window_icons(&window);
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                save_window_state(&root, window.inner_size(), last_pos.or_else(|| window.outer_position().ok()), zoom);
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent { event: WindowEvent::Resized(size), .. } => {
                // Remember the size (and last known position) as it changes:
                // one tiny JSON write per event keeps the state current even
                // if the process ends without a clean close.
                save_window_state(&root, size, last_pos, zoom);
            }
            Event::WindowEvent { event: WindowEvent::Moved(pos), .. } => {
                last_pos = Some(pos);
                save_window_state(&root, window.inner_size(), last_pos, zoom);
            }
            Event::WindowEvent { event: WindowEvent::ModifiersChanged(m), .. } => {
                modifiers = m;
            }
            Event::WindowEvent { event: WindowEvent::KeyboardInput { event: key, is_synthetic: false, .. }, .. } => {
                if key.state != ElementState::Pressed || key.repeat {
                    return;
                }
                #[cfg(target_os = "macos")]
                let primary = modifiers.contains(ModifiersState::SUPER);
                #[cfg(not(target_os = "macos"))]
                let primary = modifiers.contains(ModifiersState::CONTROL);
                // No native menu bar: Cmd/Ctrl+Q quits (saving the window
                // state first), Cmd/Ctrl +/-/0 zoom the page, F12 toggles
                // devtools where the platform supports it.
                if primary && key.physical_key == KeyCode::KeyQ {
                    save(&window, zoom);
                    *control_flow = ControlFlow::Exit;
                    return;
                }
                if primary && matches!(key.physical_key, KeyCode::Equal | KeyCode::NumpadEqual) {
                    zoom = (zoom * 1.1).clamp(0.5, 2.0);
                    let _ = webview.zoom(zoom);
                    save(&window, zoom);
                    return;
                }
                if primary && key.physical_key == KeyCode::Minus {
                    zoom = (zoom / 1.1).clamp(0.5, 2.0);
                    let _ = webview.zoom(zoom);
                    save(&window, zoom);
                    return;
                }
                if primary && key.physical_key == KeyCode::Digit0 {
                    zoom = 1.0;
                    let _ = webview.zoom(zoom);
                    save(&window, zoom);
                    return;
                }
                #[cfg(any(debug_assertions, not(target_os = "macos")))]
                if key.physical_key == KeyCode::F12 {
                    if devtools_open {
                        webview.close_devtools();
                    } else {
                        webview.open_devtools();
                    }
                    devtools_open = !devtools_open;
                }
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "windows")]
    #[test]
    fn window_icon_dimensions_follow_windows_dpi() {
        use windows::Win32::UI::WindowsAndMessaging::SM_CXSMICON;

        assert_eq!(logical_icon_size(SM_CXSMICON, 96), 16);
        assert_eq!(logical_icon_size(SM_CXSMICON, 120), 20);
        assert_eq!(logical_icon_size(SM_CXSMICON, 144), 24);
        assert_eq!(logical_icon_size(SM_CXSMICON, 192), 32);
        assert_eq!(logical_icon_size(SM_CXSMICON, 0), 16);
    }
}
