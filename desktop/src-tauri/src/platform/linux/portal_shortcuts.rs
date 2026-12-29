//! Linux Wayland global unlock shortcut integration via XDG Desktop Portal
//! (`org.freedesktop.portal.GlobalShortcuts`).
//!
//! Uses pure-Rust `zbus` over the session D-Bus so GNOME 48+/50 (Ubuntu 26.04), KDE Plasma 6,
//! and Hyprland can register and receive global overlay lock/unlock shortcuts under Wayland
//! without X11 `XGrabKey` or unsafe FFI.

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use futures_util::StreamExt;
use lyrics_types::{CoreError, CoreResult, ErrorCode};
use tauri::AppHandle;
use tokio::sync::mpsc;
use tokio::time;
use zbus::message::Type as MessageType;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, MatchRule, MessageStream, Proxy};

const PORTAL_BUS_NAME: &str = "org.freedesktop.portal.Desktop";
const PORTAL_OBJECT_PATH: &str = "/org/freedesktop/portal/desktop";
const PORTAL_HOST_REGISTRY_IFACE: &str = "org.freedesktop.host.portal.Registry";
const PORTAL_GLOBAL_SHORTCUTS_IFACE: &str = "org.freedesktop.portal.GlobalShortcuts";
const PORTAL_REQUEST_IFACE: &str = "org.freedesktop.portal.Request";
const APP_ID: &str = "org.lyricsanywhere.desktop";
const SHORTCUT_ID_TOGGLE_LOCK: &str = "toggle-overlay-lock";
const SHORTCUT_DESCRIPTION: &str = "Toggle LyricsAnywhere overlay click-through lock";

/// Timeout for non-interactive portal RPCs (`CreateSession`, `ListShortcuts`).
const PORTAL_RPC_TIMEOUT: Duration = Duration::from_secs(5);
/// Timeout for interactive `BindShortcuts` authorization dialog (user may take a moment to click Allow).
const PORTAL_BIND_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug)]
struct PortalCommand {
    shortcut: String,
    force_rebind: bool,
}

struct PortalHandle {
    tx: mpsc::UnboundedSender<PortalCommand>,
}

static PORTAL_HANDLE: OnceLock<Mutex<Option<PortalHandle>>> = OnceLock::new();
static PORTAL_AVAILABLE: AtomicBool = AtomicBool::new(false);
static TOKEN_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Returns whether the XDG Desktop Portal `GlobalShortcuts` session is currently active.
pub fn is_portal_shortcuts_active() -> bool {
    PORTAL_AVAILABLE.load(Ordering::Relaxed)
}

/// Registers or updates the Wayland global unlock shortcut via `org.freedesktop.portal.GlobalShortcuts`.
///
/// When `user_initiated` is `false` (startup), existing bound shortcuts reported by `ListShortcuts`
/// are reused silently so GNOME does not re-open the authorization modal on every launch.
pub fn register_unlock_hotkey(
    app: &AppHandle,
    shortcut: &str,
    user_initiated: bool,
) -> CoreResult<()> {
    let trimmed = shortcut.trim().to_string();
    if trimmed.is_empty() {
        return Ok(());
    }

    // Validate the trigger format eagerly so invalid syntax reports cleanly to callers.
    if to_xdg_preferred_trigger(&trimmed).is_none() {
        return Err(CoreError::new(
            ErrorCode::InvalidConfig,
            format!("Unsupported shortcut format for Wayland XDG Portal: '{trimmed}'"),
        ));
    }

    let lock = PORTAL_HANDLE.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().map_err(|_| {
        CoreError::new(
            ErrorCode::InternalError,
            "XDG Portal shortcut manager lock poisoned",
        )
    })?;

    if let Some(handle) = guard.as_ref() {
        if handle
            .tx
            .send(PortalCommand {
                shortcut: trimmed.clone(),
                force_rebind: user_initiated,
            })
            .is_ok()
        {
            return Ok(());
        }
    }

    let (tx, rx) = mpsc::unbounded_channel();
    let _ = tx.send(PortalCommand {
        shortcut: trimmed,
        force_rebind: user_initiated,
    });
    *guard = Some(PortalHandle { tx });

    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        run_portal_worker(app_handle, rx).await;
    });

    Ok(())
}

async fn run_portal_worker(app: AppHandle, mut rx: mpsc::UnboundedReceiver<PortalCommand>) {
    let conn = match Connection::session().await {
        Ok(conn) => conn,
        Err(err) => {
            eprintln!("XDG Portal GlobalShortcuts unavailable (session D-Bus error): {err}");
            return;
        }
    };

    // Best-effort host app_id registration (`xdg-desktop-portal >= 1.18`) so non-Flatpak builds
    // (`.deb`, `.AppImage`, `tauri dev`) persist shortcut authorizations under `org.lyricsanywhere.desktop`.
    register_host_app_id(&conn).await;

    let portal = match Proxy::new(
        &conn,
        PORTAL_BUS_NAME,
        PORTAL_OBJECT_PATH,
        PORTAL_GLOBAL_SHORTCUTS_IFACE,
    )
    .await
    {
        Ok(proxy) => proxy,
        Err(err) => {
            eprintln!("XDG Portal GlobalShortcuts proxy creation failed: {err}");
            return;
        }
    };

    // Quick capability probe: verify the GlobalShortcuts interface exists (`version >= 1`).
    let version = time::timeout(PORTAL_RPC_TIMEOUT, portal.get_property::<u32>("version")).await;
    match version {
        Ok(Ok(v)) if v >= 1 => {}
        Ok(Ok(_)) | Ok(Err(_)) | Err(_) => {
            eprintln!(
                "XDG Portal GlobalShortcuts is not supported by this desktop session; \
                 use the system tray menu to lock/unlock the overlay."
            );
            return;
        }
    }

    let session_handle = match create_portal_session(&conn, &portal).await {
        Ok(handle) => handle,
        Err(err) => {
            eprintln!("XDG Portal GlobalShortcuts CreateSession failed: {err}");
            return;
        }
    };

    let mut activated_stream = match subscribe_activated_signal(&conn).await {
        Some(stream) => stream,
        None => return,
    };

    PORTAL_AVAILABLE.store(true, Ordering::Relaxed);

    // Process the initial shortcut command immediately if queued.
    if let Some(cmd) = rx.recv().await {
        handle_portal_command(&conn, &portal, &session_handle, cmd).await;
    } else {
        return;
    }

    loop {
        tokio::select! {
            cmd = rx.recv() => {
                match cmd {
                    Some(cmd) => handle_portal_command(&conn, &portal, &session_handle, cmd).await,
                    None => break,
                }
            }
            maybe_msg = activated_stream.next() => {
                let Some(Ok(msg)) = maybe_msg else {
                    if maybe_msg.is_none() {
                        break;
                    }
                    continue;
                };
                if let Ok((sig_session, shortcut_id, _timestamp, _options)) = msg
                    .body()
                    .deserialize::<(OwnedObjectPath, String, u64, HashMap<String, OwnedValue>)>()
                {
                    if sig_session.as_str() == session_handle.as_str()
                        && shortcut_id == SHORTCUT_ID_TOGGLE_LOCK
                    {
                        let _ = crate::tray::toggle_overlay_locked(&app);
                    }
                }
            }
        }
    }

    PORTAL_AVAILABLE.store(false, Ordering::Relaxed);
}

async fn handle_portal_command(
    conn: &Connection,
    portal: &Proxy<'_>,
    session_handle: &OwnedObjectPath,
    cmd: PortalCommand,
) {
    let Some(preferred_trigger) = to_xdg_preferred_trigger(&cmd.shortcut) else {
        return;
    };

    if !cmd.force_rebind {
        if let Ok(existing) = list_bound_shortcut_ids(conn, portal, session_handle).await {
            if existing.iter().any(|id| id == SHORTCUT_ID_TOGGLE_LOCK) {
                return;
            }
        }
    }

    if let Err(err) = bind_toggle_shortcut(conn, portal, session_handle, &preferred_trigger).await {
        eprintln!(
            "XDG Portal GlobalShortcuts BindShortcuts for '{preferred_trigger}' did not complete: {err}"
        );
    }
}

async fn register_host_app_id(conn: &Connection) {
    if let Err(err) = ensure_desktop_entry_for_portal() {
        eprintln!("Warning: could not ensure XDG desktop entry for portal registration: {err}");
    }

    let Ok(registry) = Proxy::new(
        conn,
        PORTAL_BUS_NAME,
        PORTAL_OBJECT_PATH,
        PORTAL_HOST_REGISTRY_IFACE,
    )
    .await
    else {
        return;
    };

    let options: HashMap<&str, Value<'_>> = HashMap::new();
    match time::timeout(
        PORTAL_RPC_TIMEOUT,
        registry.call::<_, _, ()>("Register", &(APP_ID, options)),
    )
    .await
    {
        Ok(Ok(())) => {}
        Ok(Err(err)) => {
            eprintln!("XDG Portal host Registry.Register('{APP_ID}') warning: {err}");
        }
        Err(_) => {
            eprintln!("XDG Portal host Registry.Register('{APP_ID}') timed out");
        }
    }
}

/// Ensures `{APP_ID}.desktop` exists in standard XDG application directories so
/// `org.freedesktop.host.portal.Registry.Register` can resolve `GDesktopAppInfo` for
/// non-Flatpak builds (`tauri dev`, standalone binaries, `.AppImage`).
fn ensure_desktop_entry_for_portal() -> Result<(), String> {
    let filename = format!("{APP_ID}.desktop");

    // If a system package (e.g. `.deb`) already installed the desktop file, do not override it.
    let system_dirs = env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_string());
    for dir in system_dirs.split(':').filter(|d| !d.is_empty()) {
        if Path::new(dir)
            .join("applications")
            .join(&filename)
            .is_file()
        {
            return Ok(());
        }
    }

    let user_entry = user_desktop_entry_path(
        env::var_os("XDG_DATA_HOME").map(PathBuf::from).as_deref(),
        env::var_os("HOME").map(PathBuf::from).as_deref(),
    )
    .ok_or_else(|| "Neither XDG_DATA_HOME nor HOME is set".to_string())?;

    if user_entry.is_file() {
        return Ok(());
    }

    if let Some(parent) = user_entry.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create applications dir: {e}"))?;
    }

    let exe_path = env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "lyrics-anywhere-desktop".to_string());
    let content = render_portal_desktop_entry(&exe_path);

    fs::write(&user_entry, content).map_err(|e| format!("write {}: {e}", user_entry.display()))
}

pub(crate) fn user_desktop_entry_path(
    xdg_data_home: Option<&Path>,
    home: Option<&Path>,
) -> Option<PathBuf> {
    let data_home = xdg_data_home
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .or_else(|| home.map(|h| h.join(".local/share")))?;
    Some(
        data_home
            .join("applications")
            .join(format!("{APP_ID}.desktop")),
    )
}

pub(crate) fn render_portal_desktop_entry(exec_path: &str) -> String {
    let escaped_exec = if exec_path.contains([' ', '\t', '"']) {
        format!(
            "\"{}\"",
            exec_path.replace('\\', "\\\\").replace('"', "\\\"")
        )
    } else {
        exec_path.to_string()
    };

    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=LyricsAnywhere\n\
         Comment=Cross-platform floating lyrics overlay and Japanese song learning companion\n\
         Exec={escaped_exec}\n\
         Terminal=false\n\
         NoDisplay=true\n\
         Categories=AudioVideo;Audio;Music;\n\
         StartupWMClass=lyrics-anywhere-desktop\n"
    )
}

async fn create_portal_session(
    conn: &Connection,
    portal: &Proxy<'_>,
) -> Result<OwnedObjectPath, String> {
    let handle_token = next_token("lyrics_anywhere_create");
    let session_token = next_token("lyrics_anywhere_session");
    let expected_request_path = build_request_path(conn, &handle_token)?;

    let mut response_stream = subscribe_request_response(conn, &expected_request_path).await?;

    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    options.insert("handle_token", Value::from(handle_token.as_str()));
    options.insert("session_handle_token", Value::from(session_token.as_str()));

    let _request_handle: OwnedObjectPath = time::timeout(
        PORTAL_RPC_TIMEOUT,
        portal.call("CreateSession", &(options,)),
    )
    .await
    .map_err(|_| "CreateSession timed out".to_string())?
    .map_err(|err| err.to_string())?;

    let (code, results) =
        wait_for_request_response(&mut response_stream, PORTAL_RPC_TIMEOUT).await?;
    if code != 0 {
        return Err(format!(
            "CreateSession rejected with portal response code {code}"
        ));
    }

    let raw_handle = results
        .get("session_handle")
        .ok_or_else(|| "CreateSession response missing session_handle".to_string())?;
    extract_object_path(raw_handle)
        .ok_or_else(|| "CreateSession returned invalid session_handle type".to_string())
}

async fn list_bound_shortcut_ids(
    conn: &Connection,
    portal: &Proxy<'_>,
    session_handle: &OwnedObjectPath,
) -> Result<Vec<String>, String> {
    let handle_token = next_token("lyrics_anywhere_list");
    let expected_request_path = build_request_path(conn, &handle_token)?;
    let mut response_stream = subscribe_request_response(conn, &expected_request_path).await?;

    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    options.insert("handle_token", Value::from(handle_token.as_str()));

    let _request_handle: OwnedObjectPath = time::timeout(
        PORTAL_RPC_TIMEOUT,
        portal.call("ListShortcuts", &(session_handle, options)),
    )
    .await
    .map_err(|_| "ListShortcuts timed out".to_string())?
    .map_err(|err| err.to_string())?;

    let (code, results) =
        wait_for_request_response(&mut response_stream, PORTAL_RPC_TIMEOUT).await?;
    if code != 0 {
        return Err(format!("ListShortcuts returned response code {code}"));
    }

    Ok(extract_shortcut_ids_from_results(&results))
}

pub(crate) fn extract_shortcut_ids_from_results(
    results: &HashMap<String, OwnedValue>,
) -> Vec<String> {
    let mut ids = Vec::new();
    if let Some(raw_shortcuts) = results.get("shortcuts") {
        let mut val: &Value<'_> = raw_shortcuts;
        while let Value::Value(inner) = val {
            val = inner.as_ref();
        }
        if let Value::Array(arr) = val {
            for item in arr.iter() {
                if let Value::Structure(s) = item {
                    if let Some(Value::Str(id)) = s.fields().first() {
                        ids.push(id.as_str().to_string());
                    }
                }
            }
        }
    }
    ids
}

async fn bind_toggle_shortcut(
    conn: &Connection,
    portal: &Proxy<'_>,
    session_handle: &OwnedObjectPath,
    preferred_trigger: &str,
) -> Result<(), String> {
    let handle_token = next_token("lyrics_anywhere_bind");
    let expected_request_path = build_request_path(conn, &handle_token)?;
    let mut response_stream = subscribe_request_response(conn, &expected_request_path).await?;

    let mut shortcut_props: HashMap<&str, Value<'_>> = HashMap::new();
    shortcut_props.insert("description", Value::from(SHORTCUT_DESCRIPTION));
    shortcut_props.insert("preferred_trigger", Value::from(preferred_trigger));

    let shortcuts: Vec<(&str, HashMap<&str, Value<'_>>)> =
        vec![(SHORTCUT_ID_TOGGLE_LOCK, shortcut_props)];

    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    options.insert("handle_token", Value::from(handle_token.as_str()));

    let parent_window = "";
    let _request_handle: OwnedObjectPath = time::timeout(
        PORTAL_RPC_TIMEOUT,
        portal.call(
            "BindShortcuts",
            &(session_handle, shortcuts, parent_window, options),
        ),
    )
    .await
    .map_err(|_| "BindShortcuts call timed out".to_string())?
    .map_err(|err| err.to_string())?;

    let (code, _results) =
        wait_for_request_response(&mut response_stream, PORTAL_BIND_TIMEOUT).await?;
    if code == 0 {
        Ok(())
    } else if code == 1 {
        Err("user cancelled global shortcut authorization dialog".to_string())
    } else {
        Err(format!(
            "BindShortcuts failed with portal response code {code}"
        ))
    }
}

async fn subscribe_activated_signal(conn: &Connection) -> Option<MessageStream> {
    let rule = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .interface(PORTAL_GLOBAL_SHORTCUTS_IFACE)
        .ok()?
        .member("Activated")
        .ok()?
        .path(PORTAL_OBJECT_PATH)
        .ok()?
        .build();

    match MessageStream::for_match_rule(rule, conn, Some(32)).await {
        Ok(stream) => Some(stream),
        Err(err) => {
            eprintln!("Failed to subscribe to XDG Portal GlobalShortcuts.Activated: {err}");
            None
        }
    }
}

async fn subscribe_request_response(
    conn: &Connection,
    request_path: &str,
) -> Result<MessageStream, String> {
    let rule = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .interface(PORTAL_REQUEST_IFACE)
        .map_err(|e| e.to_string())?
        .member("Response")
        .map_err(|e| e.to_string())?
        .path(request_path)
        .map_err(|e| e.to_string())?
        .build();

    MessageStream::for_match_rule(rule, conn, Some(8))
        .await
        .map_err(|e| e.to_string())
}

async fn wait_for_request_response(
    stream: &mut MessageStream,
    timeout_dur: Duration,
) -> Result<(u32, HashMap<String, OwnedValue>), String> {
    let msg = time::timeout(timeout_dur, stream.next())
        .await
        .map_err(|_| "Timed out waiting for XDG Portal Request.Response".to_string())?
        .ok_or_else(|| "XDG Portal Request.Response stream closed unexpectedly".to_string())?
        .map_err(|err| err.to_string())?;

    msg.body()
        .deserialize::<(u32, HashMap<String, OwnedValue>)>()
        .map_err(|err| format!("Failed to decode XDG Portal Request.Response: {err}"))
}

fn build_request_path(conn: &Connection, handle_token: &str) -> Result<String, String> {
    let unique = conn
        .unique_name()
        .ok_or_else(|| "D-Bus connection has no unique bus name".to_string())?;
    Ok(format_portal_request_path(unique.as_str(), handle_token))
}

/// Formats the predicted XDG Desktop Portal `Request` object path from a D-Bus unique name
/// (e.g. `:1.234` + `tok` -> `/org/freedesktop/portal/desktop/request/1_234/tok`).
pub(crate) fn format_portal_request_path(unique_bus_name: &str, handle_token: &str) -> String {
    let sanitized = unique_bus_name.trim_start_matches(':').replace('.', "_");
    format!("/org/freedesktop/portal/desktop/request/{sanitized}/{handle_token}")
}

fn next_token(prefix: &str) -> String {
    let seq = TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}_{}_{seq}", std::process::id())
}

fn extract_object_path(value: &OwnedValue) -> Option<OwnedObjectPath> {
    let mut inner: &Value<'_> = value;
    while let Value::Value(nested) = inner {
        inner = nested.as_ref();
    }
    match inner {
        Value::ObjectPath(p) => OwnedObjectPath::try_from(p.as_str()).ok(),
        Value::Str(s) => ObjectPath::try_from(s.as_str())
            .ok()
            .map(OwnedObjectPath::from),
        _ => None,
    }
}

/// Converts a Tauri/human shortcut string (e.g. `"Ctrl+Alt+L"`, `"CommandOrControl+Shift+Space"`)
/// into the XDG Shortcuts Specification `preferred_trigger` format (`"<Control><Alt>l"`).
///
/// Returns `None` if the input is empty or contains no non-modifier trigger key.
pub(crate) fn to_xdg_preferred_trigger(shortcut: &str) -> Option<String> {
    let trimmed = shortcut.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut modifiers: Vec<&'static str> = Vec::new();
    let mut trigger_key: Option<String> = None;

    for raw_part in trimmed.split('+') {
        let part = raw_part.trim();
        if part.is_empty() {
            continue;
        }
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "commandorcontrol" | "cmdorctrl" => {
                if !modifiers.contains(&"<Control>") {
                    modifiers.push("<Control>");
                }
            }
            "alt" | "option" => {
                if !modifiers.contains(&"<Alt>") {
                    modifiers.push("<Alt>");
                }
            }
            "shift" => {
                if !modifiers.contains(&"<Shift>") {
                    modifiers.push("<Shift>");
                }
            }
            "super" | "meta" | "cmd" | "command" | "win" => {
                if !modifiers.contains(&"<Super>") {
                    modifiers.push("<Super>");
                }
            }
            other => {
                let keysym = normalize_xkb_keysym(other)?;
                trigger_key = Some(keysym);
            }
        }
    }

    let key = trigger_key?;
    let mut out = String::new();
    for m in modifiers {
        out.push_str(m);
    }
    out.push_str(&key);
    Some(out)
}

fn normalize_xkb_keysym(token_lower: &str) -> Option<String> {
    if token_lower.is_empty() {
        return None;
    }

    let mapped = match token_lower {
        "space" => "space",
        "enter" | "return" => "Return",
        "tab" => "Tab",
        "esc" | "escape" => "Escape",
        "backspace" => "BackSpace",
        "delete" | "del" => "Delete",
        "insert" | "ins" => "Insert",
        "home" => "Home",
        "end" => "End",
        "pageup" | "pgup" => "Page_Up",
        "pagedown" | "pgdn" => "Page_Down",
        "up" | "arrowup" => "Up",
        "down" | "arrowdown" => "Down",
        "left" | "arrowleft" => "Left",
        "right" | "arrowright" => "Right",
        "minus" | "-" => "minus",
        "equal" | "equals" | "=" => "equal",
        "plus" => "plus",
        "comma" | "," => "comma",
        "period" | "." => "period",
        "slash" | "/" => "slash",
        "backslash" | "\\" => "backslash",
        "semicolon" | ";" => "semicolon",
        "quote" | "'" => "apostrophe",
        "backquote" | "`" => "grave",
        "bracketleft" | "[" => "bracketleft",
        "bracketright" | "]" => "bracketright",
        other => {
            // Function keys F1..F24 -> uppercase "F1".."F24" per XKB keysym names.
            if let Some(num) = other.strip_prefix('f') {
                if !num.is_empty() && num.chars().all(|c| c.is_ascii_digit()) {
                    return Some(format!("F{num}"));
                }
            }
            // Single ASCII alphanumeric character (letters lowercase per XKB keysym convention).
            if other.len() == 1 && other.chars().all(|c| c.is_ascii_alphanumeric()) {
                return Some(other.to_string());
            }
            return None;
        }
    };

    Some(mapped.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_desktop_hotkeys_to_xdg_portal_preferred_triggers() {
        assert_eq!(
            to_xdg_preferred_trigger("Ctrl+Alt+L").as_deref(),
            Some("<Control><Alt>l")
        );
        assert_eq!(
            to_xdg_preferred_trigger("CommandOrControl+Shift+Space").as_deref(),
            Some("<Control><Shift>space")
        );
        assert_eq!(
            to_xdg_preferred_trigger("Super+Alt+F9").as_deref(),
            Some("<Super><Alt>F9")
        );
        assert_eq!(
            to_xdg_preferred_trigger("Ctrl+Ctrl+Alt+K").as_deref(),
            Some("<Control><Alt>k")
        );
        assert_eq!(to_xdg_preferred_trigger("F10").as_deref(), Some("F10"));
    }

    #[test]
    fn rejects_empty_or_modifier_only_hotkeys() {
        assert_eq!(to_xdg_preferred_trigger(""), None);
        assert_eq!(to_xdg_preferred_trigger("   "), None);
        assert_eq!(to_xdg_preferred_trigger("Ctrl+Alt"), None);
        assert_eq!(to_xdg_preferred_trigger("Ctrl+InvalidKeyName"), None);
    }

    #[test]
    fn formats_xdg_portal_request_object_paths_from_dbus_unique_names() {
        assert_eq!(
            format_portal_request_path(":1.234", "lyrics_anywhere_create_42_1"),
            "/org/freedesktop/portal/desktop/request/1_234/lyrics_anywhere_create_42_1"
        );
    }

    #[test]
    fn extracts_bound_shortcut_ids_from_portal_list_results() {
        let shortcut_entry: (String, HashMap<String, OwnedValue>) =
            (SHORTCUT_ID_TOGGLE_LOCK.to_string(), HashMap::new());
        let shortcuts_val = OwnedValue::try_from(Value::from(vec![shortcut_entry])).unwrap();
        let mut results = HashMap::new();
        results.insert("shortcuts".to_string(), shortcuts_val);

        let ids = extract_shortcut_ids_from_results(&results);
        assert_eq!(ids, vec![SHORTCUT_ID_TOGGLE_LOCK.to_string()]);
    }

    #[test]
    fn resolves_user_desktop_entry_path_and_renders_valid_desktop_file() {
        let p = user_desktop_entry_path(
            Some(Path::new("/tmp/xdg_data")),
            Some(Path::new("/home/tester")),
        )
        .unwrap();
        assert_eq!(
            p,
            PathBuf::from("/tmp/xdg_data/applications/org.lyricsanywhere.desktop.desktop")
        );

        let fallback = user_desktop_entry_path(None, Some(Path::new("/home/tester"))).unwrap();
        assert_eq!(
            fallback,
            PathBuf::from(
                "/home/tester/.local/share/applications/org.lyricsanywhere.desktop.desktop"
            )
        );

        let entry = render_portal_desktop_entry("/opt/My Apps/lyrics-anywhere-desktop");
        assert!(entry.contains("[Desktop Entry]"));
        assert!(entry.contains("Name=LyricsAnywhere"));
        assert!(entry.contains("Exec=\"/opt/My Apps/lyrics-anywhere-desktop\""));
        assert!(entry.contains("NoDisplay=true"));
    }
}
