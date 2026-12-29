//! Linux D-Bus MPRIS2 (`org.mpris.MediaPlayer2.Player`) media session monitor.
//!
//! Bridges Linux desktop media players (Spotify Snap/Flatpak/native, Chromium, Firefox,
//! mpv, VLC, etc.) into [`LyricsEngine::update_media_state`] using pure-Rust `zbus` over
//! the user's session D-Bus, with multi-player priority selection, user-configured app
//! ignore filtering, drift-aware reconciliation, and Spotify track-switch dirty-position
//! clamping.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::StreamExt;
use lyrics_core::LyricsEngine;
use lyrics_types::{MediaPlaybackInput, PlaybackStatus, TrackIdentity};
use tokio::time::{self, Instant};
use zbus::fdo::DBusProxy;
use zbus::message::Type as MessageType;
use zbus::zvariant::{OwnedValue, Value};
use zbus::{Connection, MatchRule, MessageStream, Proxy};

use crate::platform::IgnoredAppsProvider;

const MPRIS_PREFIX: &str = "org.mpris.MediaPlayer2.";
const MPRIS_OBJECT_PATH: &str = "/org/mpris/MediaPlayer2";
const MPRIS_PLAYER_IFACE: &str = "org.mpris.MediaPlayer2.Player";
const DBUS_PROPERTIES_IFACE: &str = "org.freedesktop.DBus.Properties";

/// Maximum time spent waiting for a single MPRIS2 player D-Bus reply before skipping it.
const DBUS_CALL_TIMEOUT: Duration = Duration::from_millis(500);
/// Drift reconciliation interval while a player is actively playing (handles players that
/// do not broadcast `Position` or occasionally skip emitting `Seeked`).
const PLAYING_RECONCILE_INTERVAL: Duration = Duration::from_millis(1_500);
/// Idle reconciliation interval when paused, stopped, or when no player is running.
const IDLE_RECONCILE_INTERVAL: Duration = Duration::from_millis(2_500);
/// Short follow-up delay after clamping a stale track-switch position so we quickly lock
/// onto the player's reset `Position`.
const DIRTY_RECHECK_DELAY: Duration = Duration::from_millis(300);
/// Small coalescing delay to merge bursty `PropertiesChanged` signals emitted on track switch.
const SIGNAL_COALESCE_DELAY: Duration = Duration::from_millis(20);
/// Minimum divergence between expected interpolated timeline and reported `Position` before
/// pushing a correction anchor while playing (keeps Core's 20 Hz clock jitter-free).
const PLAYING_DRIFT_THRESHOLD_MS: u64 = 350;
/// Minimum position delta before pushing a scrub update while paused.
const PAUSED_POSITION_DELTA_MS: u64 = 100;
/// Retry interval when the session D-Bus daemon is temporarily unavailable.
const DBUS_RETRY_INTERVAL: Duration = Duration::from_secs(3);

/// Snapshot read from a single MPRIS2 player on the session bus.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PlayerSnapshot {
    pub bus_name: String,
    pub source_app: String,
    pub track_id: Option<String>,
    pub track: Option<TrackIdentity>,
    pub status: PlaybackStatus,
    pub position_ms: u64,
    pub playback_rate: f64,
}

#[derive(Debug, Clone, PartialEq)]
struct LastPushedAnchor {
    bus_name: Option<String>,
    track_id: Option<String>,
    track: Option<TrackIdentity>,
    status: PlaybackStatus,
    position_ms: u64,
    playback_rate: f64,
    captured_at_ms: i64,
}

#[derive(Debug, Default)]
pub(crate) struct DirtyPositionGuard {
    prev_track_key: Option<(String, String, String)>,
    prev_position_ms: u64,
}

impl DirtyPositionGuard {
    /// Clamps stale trailing positions when MPRIS2 (notably Spotify Linux/Snap) emits new
    /// track `Metadata` milliseconds before resetting its `Position` property back to `0`.
    ///
    /// Returns `(sanitized_position_ms, needs_fast_recheck)`.
    pub(crate) fn sanitize(
        &mut self,
        track_id: Option<&str>,
        track: Option<&TrackIdentity>,
        raw_position_ms: u64,
    ) -> (u64, bool) {
        let Some(track) = track else {
            self.prev_track_key = None;
            self.prev_position_ms = 0;
            return (0, false);
        };

        let key = (
            track_id.unwrap_or_default().to_string(),
            track.title.clone(),
            track.artist.clone(),
        );
        let track_switched = self
            .prev_track_key
            .as_ref()
            .is_some_and(|prev| prev != &key);

        let exceeds_new_duration = track
            .duration_ms
            .is_some_and(|dur| dur > 0 && raw_position_ms > dur.saturating_add(1_000));
        let looks_like_prev_tail = self.prev_position_ms > 2_000
            && raw_position_ms > 2_000
            && raw_position_ms.abs_diff(self.prev_position_ms) <= 2_500;

        let (sanitized, needs_recheck) =
            if track_switched && (looks_like_prev_tail || exceeds_new_duration) {
                (0, true)
            } else {
                (raw_position_ms, false)
            };

        self.prev_track_key = Some(key);
        self.prev_position_ms = sanitized;
        (sanitized, needs_recheck)
    }
}

/// Spawns the asynchronous Linux D-Bus MPRIS2 media session monitor on Tauri's runtime.
pub fn start_mpris_monitor(engine: Arc<LyricsEngine>, ignored_apps: IgnoredAppsProvider) {
    tauri::async_runtime::spawn(async move {
        run_monitor_loop(engine, ignored_apps).await;
    });
}

async fn run_monitor_loop(engine: Arc<LyricsEngine>, ignored_apps: IgnoredAppsProvider) {
    let conn = loop {
        match Connection::session().await {
            Ok(conn) => break conn,
            Err(err) => {
                eprintln!("MPRIS2 session D-Bus connection failed (retrying in 3s): {err}");
                time::sleep(DBUS_RETRY_INTERVAL).await;
            }
        }
    };

    let mut props_stream = subscribe_signal(
        &conn,
        DBUS_PROPERTIES_IFACE,
        "PropertiesChanged",
        MPRIS_OBJECT_PATH,
    )
    .await;
    let mut seeked_stream =
        subscribe_signal(&conn, MPRIS_PLAYER_IFACE, "Seeked", MPRIS_OBJECT_PATH).await;
    let mut name_owner_changes = match DBusProxy::new(&conn).await {
        Ok(proxy) => proxy.receive_name_owner_changed().await.ok(),
        Err(_) => None,
    };

    let mut active_bus_name: Option<String> = None;
    let mut last_pushed: Option<LastPushedAnchor> = None;
    let mut dirty_guard = DirtyPositionGuard::default();
    let mut fast_recheck_at: Option<Instant> = None;

    // Immediate initial scan on startup.
    let mut next_reconcile = Instant::now();

    loop {
        let wake_deadline = match fast_recheck_at {
            Some(recheck) if recheck < next_reconcile => recheck,
            _ => next_reconcile,
        };

        let triggered_by_signal = tokio::select! {
            _ = time::sleep_until(wake_deadline) => false,
            msg = next_optional_message(&mut props_stream), if props_stream.is_some() => {
                if msg.is_none() {
                    props_stream = None;
                }
                true
            }
            msg = next_optional_message(&mut seeked_stream), if seeked_stream.is_some() => {
                if msg.is_none() {
                    seeked_stream = None;
                }
                true
            }
            changed = next_name_owner_change(&mut name_owner_changes), if name_owner_changes.is_some() => {
                match changed {
                    Some(true) => true,
                    Some(false) => continue,
                    None => {
                        name_owner_changes = None;
                        false
                    }
                }
            }
        };

        if triggered_by_signal {
            // Brief coalesce window to collapse back-to-back MPRIS2 bursts (e.g. Spotify track switch).
            time::sleep(SIGNAL_COALESCE_DELAY).await;
            drain_pending_signals(&mut props_stream, &mut seeked_stream);
        }

        let ignored = ignored_apps();
        let selected =
            discover_and_select_player(&conn, &ignored, active_bus_name.as_deref()).await;
        active_bus_name = selected.as_ref().map(|p| p.bus_name.clone());

        let now_ms = current_unix_ms();
        let (bus_name, track_id, track, status, raw_pos_ms, playback_rate) = match selected {
            Some(player) => (
                Some(player.bus_name),
                player.track_id,
                player.track,
                player.status,
                player.position_ms,
                player.playback_rate,
            ),
            None => (None, None, None, PlaybackStatus::Stopped, 0, 1.0),
        };

        let (position_ms, needs_recheck) =
            dirty_guard.sanitize(track_id.as_deref(), track.as_ref(), raw_pos_ms);

        fast_recheck_at = if needs_recheck {
            Some(Instant::now() + DIRTY_RECHECK_DELAY)
        } else {
            None
        };

        let candidate = LastPushedAnchor {
            bus_name,
            track_id,
            track: track.clone(),
            status,
            position_ms,
            playback_rate,
            captured_at_ms: now_ms,
        };

        if should_push_anchor(last_pushed.as_ref(), &candidate) {
            let input = MediaPlaybackInput {
                track,
                status,
                position_ms,
                playback_rate,
                captured_at_ms: now_ms,
            };

            if let Err(err) = engine.update_media_state(input) {
                eprintln!("Failed to push MPRIS2 media state into core: {err}");
            } else {
                last_pushed = Some(candidate);
            }
        }

        let reconcile_delay = if status == PlaybackStatus::Playing {
            PLAYING_RECONCILE_INTERVAL
        } else {
            IDLE_RECONCILE_INTERVAL
        };
        next_reconcile = Instant::now() + reconcile_delay;
    }
}

async fn subscribe_signal(
    conn: &Connection,
    interface: &'static str,
    member: &'static str,
    path: &'static str,
) -> Option<MessageStream> {
    let rule = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .interface(interface)
        .ok()?
        .member(member)
        .ok()?
        .path(path)
        .ok()?
        .build();

    match MessageStream::for_match_rule(rule, conn, Some(64)).await {
        Ok(stream) => Some(stream),
        Err(err) => {
            eprintln!("Failed to subscribe to MPRIS2 signal {interface}.{member}: {err}");
            None
        }
    }
}

async fn next_optional_message(stream: &mut Option<MessageStream>) -> Option<()> {
    let s = stream.as_mut()?;
    s.next().await.map(|_| ())
}

async fn next_name_owner_change(
    stream: &mut Option<zbus::fdo::NameOwnerChangedStream>,
) -> Option<bool> {
    let s = stream.as_mut()?;
    let signal = s.next().await?;
    let is_mpris = signal
        .args()
        .map(|args| args.name().starts_with(MPRIS_PREFIX))
        .unwrap_or(false);
    Some(is_mpris)
}

fn drain_pending_signals(
    props_stream: &mut Option<MessageStream>,
    seeked_stream: &mut Option<MessageStream>,
) {
    use futures_util::FutureExt;

    if let Some(stream) = props_stream.as_mut() {
        while stream.next().now_or_never().flatten().is_some() {}
    }
    if let Some(stream) = seeked_stream.as_mut() {
        while stream.next().now_or_never().flatten().is_some() {}
    }
}

async fn discover_and_select_player(
    conn: &Connection,
    ignored_apps: &[String],
    preferred_bus_name: Option<&str>,
) -> Option<PlayerSnapshot> {
    let dbus = DBusProxy::new(conn).await.ok()?;
    let names = time::timeout(DBUS_CALL_TIMEOUT, dbus.list_names())
        .await
        .ok()?
        .ok()?;

    let mut candidates = Vec::new();
    for owned_name in names {
        let bus_name = owned_name.as_str();
        if !bus_name.starts_with(MPRIS_PREFIX) {
            continue;
        }
        if is_app_ignored(bus_name, ignored_apps) {
            continue;
        }
        if let Some(snapshot) = read_player_snapshot(conn, bus_name).await {
            candidates.push(snapshot);
        }
    }

    let mut chosen = select_best_player(candidates, preferred_bus_name)?;

    // Always issue an explicit `Properties.Get("Position")` on the winning player because
    // several MPRIS2 players (including Chromium/Firefox/Spotify variants) omit or cache
    // `Position` inside `GetAll`.
    if let Some(fresh_pos_ms) = query_player_position_ms(conn, &chosen.bus_name).await {
        chosen.position_ms = fresh_pos_ms;
    }

    Some(chosen)
}

async fn read_player_snapshot(conn: &Connection, bus_name: &str) -> Option<PlayerSnapshot> {
    let props_proxy = Proxy::new(conn, bus_name, MPRIS_OBJECT_PATH, DBUS_PROPERTIES_IFACE)
        .await
        .ok()?;

    let props: HashMap<String, OwnedValue> = time::timeout(
        DBUS_CALL_TIMEOUT,
        props_proxy.call("GetAll", &(MPRIS_PLAYER_IFACE,)),
    )
    .await
    .ok()?
    .ok()?;

    let source_app = normalize_mpris_bus_name(bus_name);
    let status = props
        .get("PlaybackStatus")
        .and_then(|v| value_as_str(v))
        .map(parse_playback_status)
        .unwrap_or(PlaybackStatus::Stopped);
    let playback_rate = props
        .get("Rate")
        .and_then(|v| value_as_f64(v))
        .filter(|r| r.is_finite() && *r > 0.0)
        .unwrap_or(1.0);
    let position_ms = props
        .get("Position")
        .and_then(|v| value_as_micros_to_ms(v))
        .unwrap_or(0);

    let (track_id, track) = props
        .get("Metadata")
        .and_then(|v| parse_mpris_metadata(v, &source_app))
        .unwrap_or((None, None));

    // Ignore Spotify advertisements so they do not trigger bogus lyrics lookups.
    if track_id.as_deref().is_some_and(is_spotify_ad_track_id) {
        return Some(PlayerSnapshot {
            bus_name: bus_name.to_string(),
            source_app,
            track_id,
            track: None,
            status: PlaybackStatus::Stopped,
            position_ms: 0,
            playback_rate: 1.0,
        });
    }

    Some(PlayerSnapshot {
        bus_name: bus_name.to_string(),
        source_app,
        track_id,
        track,
        status,
        position_ms,
        playback_rate,
    })
}

async fn query_player_position_ms(conn: &Connection, bus_name: &str) -> Option<u64> {
    let props_proxy = Proxy::new(conn, bus_name, MPRIS_OBJECT_PATH, DBUS_PROPERTIES_IFACE)
        .await
        .ok()?;

    let raw: OwnedValue = time::timeout(
        DBUS_CALL_TIMEOUT,
        props_proxy.call("Get", &(MPRIS_PLAYER_IFACE, "Position")),
    )
    .await
    .ok()?
    .ok()?;

    value_as_micros_to_ms(&raw)
}

/// Determines whether `candidate` carries a meaningful state transition or timeline drift
/// that should be pushed into [`LyricsEngine::update_media_state`].
fn should_push_anchor(prev: Option<&LastPushedAnchor>, next: &LastPushedAnchor) -> bool {
    let Some(prev) = prev else {
        return true;
    };

    if prev.bus_name != next.bus_name
        || prev.track_id != next.track_id
        || prev.track != next.track
        || prev.status != next.status
        || (prev.playback_rate - next.playback_rate).abs() > 1e-3
    {
        return true;
    }

    if next.status == PlaybackStatus::Playing {
        let elapsed_ms = next
            .captured_at_ms
            .saturating_sub(prev.captured_at_ms)
            .max(0) as f64;
        let expected_ms = prev
            .position_ms
            .saturating_add((elapsed_ms * prev.playback_rate).round() as u64);
        next.position_ms.abs_diff(expected_ms) > PLAYING_DRIFT_THRESHOLD_MS
    } else {
        next.position_ms.abs_diff(prev.position_ms) > PAUSED_POSITION_DELTA_MS
    }
}

/// Selects the highest-priority active MPRIS2 player deterministically.
pub(crate) fn select_best_player(
    candidates: Vec<PlayerSnapshot>,
    preferred_bus_name: Option<&str>,
) -> Option<PlayerSnapshot> {
    candidates.into_iter().max_by(|a, b| {
        player_rank(a, preferred_bus_name)
            .cmp(&player_rank(b, preferred_bus_name))
            .then_with(|| b.bus_name.cmp(&a.bus_name))
    })
}

fn player_rank(
    player: &PlayerSnapshot,
    preferred_bus_name: Option<&str>,
) -> (u8, bool, bool, bool) {
    let status_score = match player.status {
        PlaybackStatus::Playing => 3,
        PlaybackStatus::Paused => 2,
        PlaybackStatus::Stopped => 1,
    };
    let has_track = player.track.is_some();
    let is_dedicated = is_dedicated_music_player(&player.source_app);
    let is_sticky = preferred_bus_name == Some(player.bus_name.as_str());
    (status_score, has_track, is_dedicated, is_sticky)
}

fn is_dedicated_music_player(source_app: &str) -> bool {
    matches!(
        source_app,
        "spotify"
            | "apple-music"
            | "netease"
            | "yesplaymusic"
            | "rhythmbox"
            | "clementine"
            | "strawberry"
            | "audacious"
            | "elisa"
            | "lollypop"
            | "amberol"
            | "cmus"
            | "mpd"
            | "mpv"
            | "vlc"
    )
}

/// Normalizes an MPRIS2 well-known bus name into a concise lowercase app identifier.
pub(crate) fn normalize_mpris_bus_name(bus_name: &str) -> String {
    let trimmed = bus_name.trim();
    let suffix = trimmed
        .strip_prefix(MPRIS_PREFIX)
        .unwrap_or(trimmed)
        .to_ascii_lowercase();
    if suffix.is_empty() {
        return "unknown".to_string();
    }

    // Strip `.instance1234` / `.instance_1_23` suffixes appended by Chromium/Firefox/Electron.
    let base = suffix.split(".instance").next().unwrap_or(&suffix);

    if base.contains("spotify") {
        return "spotify".to_string();
    }
    if base.contains("netease") || base.contains("cloudmusic") {
        return "netease".to_string();
    }
    if base.contains("yesplaymusic") {
        return "yesplaymusic".to_string();
    }
    if base.contains("applemusic") {
        return "apple-music".to_string();
    }
    if base.starts_with("chromium") {
        return "chromium".to_string();
    }
    if base.starts_with("chrome") || base.starts_with("google-chrome") {
        return "chrome".to_string();
    }
    if base.starts_with("firefox") {
        return "firefox".to_string();
    }

    base.to_string()
}

/// Returns `true` when `bus_name` or its normalized identifier matches any user-ignored pattern.
pub(crate) fn is_app_ignored(bus_name: &str, ignored_apps: &[String]) -> bool {
    if ignored_apps.is_empty() {
        return false;
    }
    let lower = bus_name.to_ascii_lowercase();
    let normalized = normalize_mpris_bus_name(bus_name);
    ignored_apps.iter().any(|pattern| {
        let pat = pattern.trim().to_ascii_lowercase();
        !pat.is_empty() && (lower.contains(&pat) || normalized.contains(&pat))
    })
}

pub(crate) fn is_spotify_ad_track_id(track_id: &str) -> bool {
    let lower = track_id.to_ascii_lowercase();
    lower.contains("/com/spotify/ad/") || lower.starts_with("spotify:ad:")
}

pub(crate) fn parse_playback_status(raw: &str) -> PlaybackStatus {
    match raw.trim().to_ascii_lowercase().as_str() {
        "playing" => PlaybackStatus::Playing,
        "paused" => PlaybackStatus::Paused,
        _ => PlaybackStatus::Stopped,
    }
}

/// Parses an MPRIS2 `Metadata` (`a{sv}`) D-Bus dictionary into `(track_id, Option<TrackIdentity>)`.
pub(crate) fn parse_mpris_metadata(
    value: &OwnedValue,
    source_app: &str,
) -> Option<(Option<String>, Option<TrackIdentity>)> {
    let inner = unwrap_value(value);
    let Value::Dict(dict) = inner else {
        return None;
    };

    let mut title = String::new();
    let mut artist = String::new();
    let mut album: Option<String> = None;
    let mut duration_ms: Option<u64> = None;
    let mut track_id: Option<String> = None;

    for (k, v) in dict.iter() {
        let Some(key) = value_as_str(k) else {
            continue;
        };
        match key {
            "xesam:title" => {
                if let Some(s) = value_as_str(v) {
                    title = s.trim().to_string();
                }
            }
            "xesam:artist" => {
                artist = extract_artists(v);
            }
            "xesam:album" => {
                album = value_as_str(v)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
            "mpris:length" => {
                duration_ms = value_as_micros_to_ms(v).filter(|&ms| ms > 0);
            }
            "mpris:trackid" => {
                track_id = extract_track_id(v);
            }
            _ => {}
        }
    }

    let track = if title.is_empty() {
        None
    } else {
        Some(TrackIdentity {
            title,
            artist,
            album,
            duration_ms,
            source_app: source_app.to_string(),
        })
    };

    Some((track_id, track))
}

fn unwrap_value<'a>(mut value: &'a Value<'a>) -> &'a Value<'a> {
    while let Value::Value(inner) = value {
        value = inner.as_ref();
    }
    value
}

fn value_as_str<'a>(value: &'a Value<'a>) -> Option<&'a str> {
    match unwrap_value(value) {
        Value::Str(s) => Some(s.as_str()),
        _ => None,
    }
}

fn extract_track_id(value: &Value<'_>) -> Option<String> {
    match unwrap_value(value) {
        Value::ObjectPath(p) => Some(p.as_str().to_string()),
        Value::Str(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        _ => None,
    }
}

fn extract_artists(value: &Value<'_>) -> String {
    match unwrap_value(value) {
        Value::Array(arr) => arr
            .iter()
            .filter_map(|item| value_as_str(item).map(str::trim))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        Value::Str(s) => s.trim().to_string(),
        _ => String::new(),
    }
}

fn value_as_f64(value: &Value<'_>) -> Option<f64> {
    match unwrap_value(value) {
        Value::F64(v) => Some(*v),
        Value::I64(v) => Some(*v as f64),
        Value::U64(v) => Some(*v as f64),
        Value::I32(v) => Some(*v as f64),
        Value::U32(v) => Some(*v as f64),
        _ => None,
    }
}

/// Converts a D-Bus microsecond value (`i64`, `u64`, `i32`, `u32`, or `f64`) into milliseconds.
/// Handles both spec-compliant `i64` and Spotify Linux's historical `u64` `mpris:length`.
pub(crate) fn value_as_micros_to_ms(value: &Value<'_>) -> Option<u64> {
    match unwrap_value(value) {
        Value::I64(us) => Some((*us).max(0) as u64 / 1_000),
        Value::U64(us) => Some(*us / 1_000),
        Value::I32(us) => Some((*us).max(0) as u64 / 1_000),
        Value::U32(us) => Some(*us as u64 / 1_000),
        Value::F64(us) if us.is_finite() => Some((*us).max(0.0) as u64 / 1_000),
        _ => None,
    }
}

fn current_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::{Dict, ObjectPath};

    fn sample_track(title: &str, artist: &str, duration_ms: Option<u64>) -> TrackIdentity {
        TrackIdentity {
            title: title.to_string(),
            artist: artist.to_string(),
            album: None,
            duration_ms,
            source_app: "spotify".to_string(),
        }
    }

    #[test]
    fn normalizes_common_linux_mpris_bus_names() {
        assert_eq!(
            normalize_mpris_bus_name("org.mpris.MediaPlayer2.spotify"),
            "spotify"
        );
        assert_eq!(
            normalize_mpris_bus_name("org.mpris.MediaPlayer2.spotify.instance1234"),
            "spotify"
        );
        assert_eq!(
            normalize_mpris_bus_name("org.mpris.MediaPlayer2.chromium.instance4242"),
            "chromium"
        );
        assert_eq!(
            normalize_mpris_bus_name("org.mpris.MediaPlayer2.firefox.instance_1_99"),
            "firefox"
        );
        assert_eq!(
            normalize_mpris_bus_name("org.mpris.MediaPlayer2.mpv"),
            "mpv"
        );
        assert_eq!(
            normalize_mpris_bus_name("org.mpris.MediaPlayer2.plasma-browser-integration"),
            "plasma-browser-integration"
        );
        assert_eq!(normalize_mpris_bus_name(""), "unknown");
    }

    #[test]
    fn matches_ignored_app_patterns_against_raw_and_normalized_names() {
        let ignored = vec!["firefox".to_string(), "plasma-browser".to_string()];
        assert!(is_app_ignored(
            "org.mpris.MediaPlayer2.firefox.instance_1_22",
            &ignored
        ));
        assert!(is_app_ignored(
            "org.mpris.MediaPlayer2.plasma-browser-integration",
            &ignored
        ));
        assert!(!is_app_ignored("org.mpris.MediaPlayer2.spotify", &ignored));
    }

    #[test]
    fn parses_spotify_metadata_with_u64_length_and_artist_array() {
        let mut dict: Dict<'_, '_> = Dict::new(
            &zbus::zvariant::Signature::Str,
            &zbus::zvariant::Signature::Variant,
        );
        dict.append(
            Value::from("xesam:title"),
            Value::new(Value::from("夜に駆ける")),
        )
        .unwrap();
        dict.append(
            Value::from("xesam:artist"),
            Value::new(Value::from(vec!["YOASOBI", "Ayase"])),
        )
        .unwrap();
        dict.append(
            Value::from("xesam:album"),
            Value::new(Value::from("THE BOOK")),
        )
        .unwrap();
        // Spotify Linux historically emits u64 microseconds for mpris:length.
        dict.append(
            Value::from("mpris:length"),
            Value::new(Value::U64(261_000_000)),
        )
        .unwrap();
        dict.append(
            Value::from("mpris:trackid"),
            Value::new(Value::ObjectPath(
                ObjectPath::try_from("/com/spotify/track/3dPtXHP0oXQ4HCWHsOA9js").unwrap(),
            )),
        )
        .unwrap();

        let owned = OwnedValue::try_from(Value::Dict(dict)).unwrap();
        let (track_id, track) = parse_mpris_metadata(&owned, "spotify").unwrap();
        assert_eq!(
            track_id.as_deref(),
            Some("/com/spotify/track/3dPtXHP0oXQ4HCWHsOA9js")
        );
        let track = track.expect("track should be parsed");
        assert_eq!(track.title, "夜に駆ける");
        assert_eq!(track.artist, "YOASOBI, Ayase");
        assert_eq!(track.album.as_deref(), Some("THE BOOK"));
        assert_eq!(track.duration_ms, Some(261_000));
        assert_eq!(track.source_app, "spotify");
    }

    #[test]
    fn detects_spotify_ad_track_ids() {
        assert!(is_spotify_ad_track_id("/com/spotify/ad/abc123"));
        assert!(is_spotify_ad_track_id("spotify:ad:xyz"));
        assert!(!is_spotify_ad_track_id("/com/spotify/track/abc123"));
    }

    #[test]
    fn dirty_position_guard_clamps_stale_spotify_tail_on_track_switch() {
        let mut guard = DirtyPositionGuard::default();
        let track_a = sample_track("Track A", "YOASOBI", Some(240_000));
        let track_b = sample_track("Track B", "YOASOBI", Some(195_000));

        let (p1, recheck1) = guard.sanitize(Some("/t/1"), Some(&track_a), 238_000);
        assert_eq!(p1, 238_000);
        assert!(!recheck1);

        // Spotify emits Track B metadata while Position still reads Track A's trailing 238s.
        let (p2, recheck2) = guard.sanitize(Some("/t/2"), Some(&track_b), 238_400);
        assert_eq!(p2, 0);
        assert!(recheck2);

        // Fast follow-up query returns Track B's true reset position.
        let (p3, recheck3) = guard.sanitize(Some("/t/2"), Some(&track_b), 320);
        assert_eq!(p3, 320);
        assert!(!recheck3);
    }

    #[test]
    fn select_best_player_prefers_playing_dedicated_music_player_over_browser() {
        let browser = PlayerSnapshot {
            bus_name: "org.mpris.MediaPlayer2.chromium.instance10".to_string(),
            source_app: "chromium".to_string(),
            track_id: Some("/1".to_string()),
            track: Some(sample_track("Video", "YouTube", Some(100_000))),
            status: PlaybackStatus::Playing,
            position_ms: 5_000,
            playback_rate: 1.0,
        };
        let spotify = PlayerSnapshot {
            bus_name: "org.mpris.MediaPlayer2.spotify".to_string(),
            source_app: "spotify".to_string(),
            track_id: Some("/2".to_string()),
            track: Some(sample_track("Idol", "YOASOBI", Some(213_000))),
            status: PlaybackStatus::Playing,
            position_ms: 12_000,
            playback_rate: 1.0,
        };

        let chosen = select_best_player(vec![browser, spotify], None).unwrap();
        assert_eq!(chosen.source_app, "spotify");
    }

    #[test]
    fn should_push_anchor_suppresses_small_playing_drift_but_pushes_seeks() {
        let track = sample_track("Idol", "YOASOBI", Some(213_000));
        let prev = LastPushedAnchor {
            bus_name: Some("org.mpris.MediaPlayer2.spotify".to_string()),
            track_id: Some("/t/1".to_string()),
            track: Some(track.clone()),
            status: PlaybackStatus::Playing,
            position_ms: 10_000,
            playback_rate: 1.0,
            captured_at_ms: 1_000_000,
        };

        // 1.5s later, position advanced by 1480ms (20ms drift <= 350ms threshold) -> suppress.
        let normal = LastPushedAnchor {
            position_ms: 11_480,
            captured_at_ms: 1_001_500,
            ..prev.clone()
        };
        assert!(!should_push_anchor(Some(&prev), &normal));

        // User seeked forward to 45s -> must push immediately.
        let seeked = LastPushedAnchor {
            position_ms: 45_000,
            captured_at_ms: 1_001_500,
            ..prev.clone()
        };
        assert!(should_push_anchor(Some(&prev), &seeked));
    }
}
