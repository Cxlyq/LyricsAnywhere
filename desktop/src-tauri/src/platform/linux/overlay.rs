//! Linux desktop session detection and GTK3/Wayland/X11 click-through overlay control.
//!
//! Fixes `tao`'s Linux `set_ignore_cursor_events` quirk where applying a 1x1 region only to the
//! raw `GdkWindow` gets overwritten by GTK3 on Wayland surface commits / redraws. Instead, we
//! apply a genuinely empty `cairo::Region` persistently at the `GtkWidget` level (top-level
//! `GtkApplicationWindow` plus descendant container/WebView widgets) and synchronize the
//! realized `GdkWindow`s on the GTK main thread.

use std::env;

use gtk::cairo::Region;
use gtk::prelude::{Cast, ContainerExt, GtkWindowExt, WidgetExt};
use lyrics_types::{CoreError, CoreResult, ErrorCode};
use tauri::WebviewWindow;

/// Active Linux display server / compositor family detected from session environment variables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxSessionKind {
    X11,
    WaylandGnome,
    WaylandKde,
    WaylandWlroots,
    WaylandOther,
}

impl LinuxSessionKind {
    /// Returns `true` when running under a Wayland compositor.
    pub fn is_wayland(self) -> bool {
        !matches!(self, Self::X11)
    }
}

/// Detects the current Linux desktop session type from standard XDG/Wayland env vars.
pub fn current_session_kind() -> LinuxSessionKind {
    let session_type = env::var("XDG_SESSION_TYPE").unwrap_or_default();
    let current_desktop = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let wayland_display = env::var("WAYLAND_DISPLAY").unwrap_or_default();
    detect_session_kind(&session_type, &current_desktop, &wayland_display)
}

/// Pure, unit-testable session classifier.
pub(crate) fn detect_session_kind(
    xdg_session_type: &str,
    xdg_current_desktop: &str,
    wayland_display: &str,
) -> LinuxSessionKind {
    let session = xdg_session_type.trim().to_ascii_lowercase();
    let is_wayland =
        session == "wayland" || (session.is_empty() && !wayland_display.trim().is_empty());

    if !is_wayland {
        return LinuxSessionKind::X11;
    }

    let desktop = xdg_current_desktop.trim().to_ascii_lowercase();
    if desktop.contains("gnome") || desktop.contains("ubuntu") {
        LinuxSessionKind::WaylandGnome
    } else if desktop.contains("kde") || desktop.contains("plasma") {
        LinuxSessionKind::WaylandKde
    } else if desktop.contains("sway")
        || desktop.contains("hyprland")
        || desktop.contains("river")
        || desktop.contains("wayfire")
        || desktop.contains("wlroots")
    {
        LinuxSessionKind::WaylandWlroots
    } else {
        LinuxSessionKind::WaylandOther
    }
}

/// Applies pointer click-through locking and always-on-top hint to the Linux overlay window.
pub fn set_overlay_click_through(window: &WebviewWindow, locked: bool) -> CoreResult<()> {
    let win_for_main = window.clone();
    window
        .run_on_main_thread(move || {
            if let Ok(gtk_win) = win_for_main.gtk_window() {
                apply_gtk_click_through(&gtk_win, locked);
            }
        })
        .map_err(|err| {
            CoreError::new(
                ErrorCode::InternalError,
                format!("Failed to dispatch Linux overlay click-through update: {err}"),
            )
        })?;

    // Request always-on-top (honored natively on X11/XWayland; harmlessly ignored by GNOME Mutter
    // until optional GNOME Shell extension support is installed).
    let _ = window.set_always_on_top(true);
    Ok(())
}

fn apply_gtk_click_through(gtk_win: &gtk::ApplicationWindow, locked: bool) {
    if locked {
        let empty = Region::create();
        gtk_win.set_accept_focus(false);
        apply_widget_input_shape_recursive(gtk_win.upcast_ref::<gtk::Widget>(), Some(&empty), true);
        if let Some(gdk_win) = gtk_win.window() {
            gdk_win.input_shape_combine_region(&empty, 0, 0);
        }
    } else {
        gtk_win.set_accept_focus(true);
        apply_widget_input_shape_recursive(gtk_win.upcast_ref::<gtk::Widget>(), None, true);
    }

    // Force an immediate frame redraw so GTK3 commits the updated wl_surface input region on Wayland.
    gtk_win.queue_draw();
}

fn apply_widget_input_shape_recursive(
    widget: &gtk::Widget,
    region: Option<&Region>,
    is_toplevel: bool,
) {
    if widget.has_window() {
        widget.input_shape_combine_region(region);

        if let Some(gdk_win) = widget.window() {
            if !is_toplevel {
                gdk_win.set_pass_through(region.is_some());
            }
            if let Some(empty) = region {
                gdk_win.input_shape_combine_region(empty, 0, 0);
            }
        }
    }

    if let Ok(container) = widget.clone().downcast::<gtk::Container>() {
        for child in container.children() {
            apply_widget_input_shape_recursive(&child, region, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_x11_and_wayland_desktop_sessions_accurately() {
        assert_eq!(
            detect_session_kind("wayland", "ubuntu:GNOME", "wayland-0"),
            LinuxSessionKind::WaylandGnome
        );
        assert_eq!(
            detect_session_kind("wayland", "KDE", "wayland-0"),
            LinuxSessionKind::WaylandKde
        );
        assert_eq!(
            detect_session_kind("wayland", "Hyprland", "wayland-1"),
            LinuxSessionKind::WaylandWlroots
        );
        assert_eq!(
            detect_session_kind("wayland", "sway", "wayland-0"),
            LinuxSessionKind::WaylandWlroots
        );
        assert_eq!(
            detect_session_kind("x11", "ubuntu:GNOME", ""),
            LinuxSessionKind::X11
        );
        assert_eq!(
            detect_session_kind("", "GNOME", "wayland-0"),
            LinuxSessionKind::WaylandGnome
        );
        assert_eq!(
            detect_session_kind("wayland", "COSMIC", "wayland-0"),
            LinuxSessionKind::WaylandOther
        );
        assert!(!LinuxSessionKind::X11.is_wayland());
        assert!(LinuxSessionKind::WaylandGnome.is_wayland());
    }
}
