//! Guardrails for the native desktop icon path.

#[test]
fn windows_window_leaves_icon_size_to_the_executable() {
    let source = include_str!("../src/main.rs");
    assert!(source.contains("with_taskbar_icon(None)"));
    assert!(source.contains("WM_SETICON"));
    assert!(source.contains("troupe.ico"));
    assert!(source.contains("refresh_window_icons(&window)"));
    assert!(!source.contains("fn app_icon()"));
    assert!(!source.contains("with_window_icon(Some("));
}
