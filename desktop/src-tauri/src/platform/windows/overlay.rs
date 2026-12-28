//! Windows 11 overlay window click-through & topmost helper.

use lyrics_types::{CoreError, CoreResult, ErrorCode};
use tauri::WebviewWindow;

/// Toggles Win32 pointer click-through (`WS_EX_TRANSPARENT`) while keeping the overlay topmost.
pub fn set_overlay_click_through(window: &WebviewWindow, locked: bool) -> CoreResult<()> {
    window.set_ignore_cursor_events(locked).map_err(|err| {
        CoreError::new(
            ErrorCode::InternalError,
            format!("Failed to update Windows overlay click-through state: {err}"),
        )
    })?;
    let _ = window.set_always_on_top(true);
    Ok(())
}
