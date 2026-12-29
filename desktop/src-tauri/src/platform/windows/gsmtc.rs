//! Windows 11 WinRT GSMTC (Global System Media Transport Controls) media session monitor.
//!
//! Bridges sparse Windows media transport anchors (Spotify, Apple Music, browsers, etc.)
//! into [`LyricsEngine::update_media_state`] with track-switch dirty-position filtering
//! per `docs/platforms/windows.md` §4.1.

use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use lyrics_core::LyricsEngine;
use lyrics_types::{MediaPlaybackInput, PlaybackStatus, TrackIdentity};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    CurrentSessionChangedEventArgs, GlobalSystemMediaTransportControlsSession,
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus, MediaPropertiesChangedEventArgs,
    PlaybackInfoChangedEventArgs, SessionsChangedEventArgs, TimelinePropertiesChangedEventArgs,
};

use crate::platform::IgnoredAppsProvider;

/// Milliseconds between Windows FILETIME epoch (`1601-01-01`) and Unix epoch (`1970-01-01`).
const WINDOWS_TO_UNIX_EPOCH_MS: i64 = 11_644_473_600_000;
/// WinRT ticks (100ns units) per millisecond.
const TICKS_PER_MS: i64 = 10_000;
/// Reconciliation interval guaranteeing session recovery even if a WinRT event is missed.
const RECONCILE_INTERVAL: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ObservedMediaState {
    pub raw_app_id: String,
    pub source_app: String,
    pub track: Option<TrackIdentity>,
    pub status: PlaybackStatus,
    pub position_ms: u64,
    pub playback_rate: f64,
    pub last_updated_ticks: i64,
}

#[derive(Debug, Default)]
struct DirtyPositionGuard {
    prev_track_key: Option<(String, String)>,
    prev_last_updated_ticks: i64,
}

impl DirtyPositionGuard {
    /// Clamps stale trailing positions when WinRT emits `MediaPropertiesChanged`
    /// slightly before `TimelinePropertiesChanged` on track transitions.
    fn sanitize(
        &mut self,
        track: Option<&TrackIdentity>,
        raw_position_ms: u64,
        last_updated_ticks: i64,
        now_ms: i64,
    ) -> (u64, i64) {
        let Some(track) = track else {
            self.prev_track_key = None;
            self.prev_last_updated_ticks = 0;
            return (0, now_ms);
        };

        let key = (track.title.clone(), track.artist.clone());
        let track_switched = self
            .prev_track_key
            .as_ref()
            .is_some_and(|prev| prev != &key);

        let result = if track_switched
            && last_updated_ticks == self.prev_last_updated_ticks
            && raw_position_ms > 2_000
        {
            (0, now_ms)
        } else {
            let captured_at_ms =
                winrt_datetime_to_unix_ms(last_updated_ticks, now_ms).unwrap_or(now_ms);
            (raw_position_ms, captured_at_ms)
        };

        self.prev_track_key = Some(key);
        self.prev_last_updated_ticks = last_updated_ticks;
        result
    }
}

/// Spawns the dedicated Windows 11 GSMTC listener thread.
pub fn start_gsmtc_monitor(engine: Arc<LyricsEngine>, ignored_apps: IgnoredAppsProvider) {
    let _ = thread::Builder::new()
        .name("win11-gsmtc-monitor".to_string())
        .spawn(move || {
            run_monitor_loop(engine, ignored_apps);
        });
}

fn run_monitor_loop(engine: Arc<LyricsEngine>, ignored_apps: IgnoredAppsProvider) {
    let manager = loop {
        match GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .and_then(|op| op.join())
        {
            Ok(mgr) => break mgr,
            Err(err) => {
                eprintln!("GSMTC RequestAsync failed (retrying in 3s): {err}");
                thread::sleep(Duration::from_secs(3));
            }
        }
    };

    let (tx, rx) = mpsc::channel::<()>();
    let _manager_tokens = register_manager_events(&manager, tx.clone());

    let mut bound_session_id: Option<String> = None;
    let mut _session_tokens: Option<(GlobalSystemMediaTransportControlsSession, i64, i64, i64)> =
        None;
    let mut last_pushed: Option<ObservedMediaState> = None;
    let mut dirty_guard = DirtyPositionGuard::default();

    // Trigger an immediate initial snapshot on startup.
    let _ = tx.send(());

    loop {
        let _ = rx.recv_timeout(RECONCILE_INTERVAL);
        // Drain coalesced notifications triggered together by WinRT.
        while rx.try_recv().is_ok() {}

        let ignored = ignored_apps();
        let selected = select_best_session(&manager, &ignored, bound_session_id.as_deref());

        let (next_session_id, active_session, observed) = match selected {
            Some((session, obs)) => (Some(obs.raw_app_id.clone()), Some(session), obs),
            None => (
                None,
                None,
                ObservedMediaState {
                    raw_app_id: String::new(),
                    source_app: "unknown".to_string(),
                    track: None,
                    status: PlaybackStatus::Stopped,
                    position_ms: 0,
                    playback_rate: 1.0,
                    last_updated_ticks: 0,
                },
            ),
        };

        if next_session_id != bound_session_id {
            bound_session_id = next_session_id;
            _session_tokens = active_session
                .as_ref()
                .and_then(|s| register_session_events(s, tx.clone()));
        }

        if last_pushed.as_ref() == Some(&observed) {
            continue;
        }

        let now_ms = current_unix_ms();
        let (position_ms, captured_at_ms) = dirty_guard.sanitize(
            observed.track.as_ref(),
            observed.position_ms,
            observed.last_updated_ticks,
            now_ms,
        );

        let input = MediaPlaybackInput {
            track: observed.track.clone(),
            status: observed.status,
            position_ms,
            playback_rate: observed.playback_rate,
            captured_at_ms,
        };

        if let Err(err) = engine.update_media_state(input) {
            eprintln!("Failed to push GSMTC media state into core: {err}");
        }

        last_pushed = Some(observed);
    }
}

fn register_manager_events(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
    tx: Sender<()>,
) -> (Option<i64>, Option<i64>) {
    let tx_current = tx.clone();
    let current_handler = TypedEventHandler::<
        GlobalSystemMediaTransportControlsSessionManager,
        CurrentSessionChangedEventArgs,
    >::new(move |_, _| {
        let _ = tx_current.send(());
        Ok(())
    });
    let sessions_handler = TypedEventHandler::<
        GlobalSystemMediaTransportControlsSessionManager,
        SessionsChangedEventArgs,
    >::new(move |_, _| {
        let _ = tx.send(());
        Ok(())
    });
    (
        manager.CurrentSessionChanged(&current_handler).ok(),
        manager.SessionsChanged(&sessions_handler).ok(),
    )
}

fn register_session_events(
    session: &GlobalSystemMediaTransportControlsSession,
    tx: Sender<()>,
) -> Option<(GlobalSystemMediaTransportControlsSession, i64, i64, i64)> {
    let tx_media = tx.clone();
    let media_handler = TypedEventHandler::<
        GlobalSystemMediaTransportControlsSession,
        MediaPropertiesChangedEventArgs,
    >::new(move |_, _| {
        let _ = tx_media.send(());
        Ok(())
    });

    let tx_timeline = tx.clone();
    let timeline_handler = TypedEventHandler::<
        GlobalSystemMediaTransportControlsSession,
        TimelinePropertiesChangedEventArgs,
    >::new(move |_, _| {
        let _ = tx_timeline.send(());
        Ok(())
    });

    let playback_handler = TypedEventHandler::<
        GlobalSystemMediaTransportControlsSession,
        PlaybackInfoChangedEventArgs,
    >::new(move |_, _| {
        let _ = tx.send(());
        Ok(())
    });

    let t1 = session.MediaPropertiesChanged(&media_handler).ok()?;
    let t2 = session.TimelinePropertiesChanged(&timeline_handler).ok()?;
    let t3 = session.PlaybackInfoChanged(&playback_handler).ok()?;

    Some((session.clone(), t1, t2, t3))
}

fn select_best_session(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
    ignored_apps: &[String],
    preferred_app_id: Option<&str>,
) -> Option<(
    GlobalSystemMediaTransportControlsSession,
    ObservedMediaState,
)> {
    let current_session = manager.GetCurrentSession().ok();
    let current_app_id = current_session
        .as_ref()
        .and_then(|s| s.SourceAppUserModelId().ok())
        .map(|s| s.to_string());

    let mut entries: Vec<(
        GlobalSystemMediaTransportControlsSession,
        ObservedMediaState,
    )> = Vec::new();

    if let Ok(sessions) = manager.GetSessions() {
        let count = sessions.Size().unwrap_or(0);
        for i in 0..count {
            let Ok(session) = sessions.GetAt(i) else {
                continue;
            };
            let app_id = session
                .SourceAppUserModelId()
                .map(|s| s.to_string())
                .unwrap_or_default();
            if is_app_ignored(&app_id, ignored_apps) {
                continue;
            }
            let obs = read_session_state(&session);
            entries.push((session, obs));
        }
    }

    // Fallback to GetCurrentSession() if GetSessions() returned nothing usable.
    if entries.is_empty() {
        if let Some(session) = current_session {
            let app_id = current_app_id.as_deref().unwrap_or_default();
            if !is_app_ignored(app_id, ignored_apps) {
                let obs = read_session_state(&session);
                entries.push((session, obs));
            }
        }
    }

    let best_idx = select_best_candidate_index(
        &entries
            .iter()
            .map(|(_, obs)| obs.clone())
            .collect::<Vec<_>>(),
        preferred_app_id,
        current_app_id.as_deref(),
    )?;
    Some(entries.swap_remove(best_idx))
}

/// Deterministic 4-tier multi-player session selector mirroring Linux MPRIS2:
/// 1. Playing dedicated music player (tier 4)
/// 2. Playing other media app such as browser/video player (tier 3)
/// 3. Non-playing dedicated music player (tier 2, Paused > Stopped)
/// 4. Any other session (tier 1)
pub(crate) fn select_best_candidate_index(
    candidates: &[ObservedMediaState],
    preferred_app_id: Option<&str>,
    windows_current_app_id: Option<&str>,
) -> Option<usize> {
    candidates
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| {
            session_rank(a, preferred_app_id, windows_current_app_id)
                .cmp(&session_rank(b, preferred_app_id, windows_current_app_id))
                .then_with(|| b.raw_app_id.cmp(&a.raw_app_id))
        })
        .map(|(idx, _)| idx)
}

fn session_rank(
    obs: &ObservedMediaState,
    preferred_app_id: Option<&str>,
    windows_current_app_id: Option<&str>,
) -> (u8, bool, u8, bool, bool) {
    let is_playing = obs.status == PlaybackStatus::Playing;
    let is_music = is_dedicated_music_player(&obs.source_app);
    let tier = match (is_playing, is_music) {
        (true, true) => 4,
        (true, false) => 3,
        (false, true) => 2,
        (false, false) => 1,
    };
    let has_track = obs.track.is_some();
    let status_score = match obs.status {
        PlaybackStatus::Playing => 3,
        PlaybackStatus::Paused => 2,
        PlaybackStatus::Stopped => 1,
    };
    let is_sticky = preferred_app_id.is_some_and(|p| p == obs.raw_app_id);
    let is_windows_current = windows_current_app_id.is_some_and(|c| c == obs.raw_app_id);
    (tier, has_track, status_score, is_sticky, is_windows_current)
}

pub(crate) fn is_dedicated_music_player(source_app: &str) -> bool {
    matches!(
        source_app,
        "spotify"
            | "apple-music"
            | "netease"
            | "qqmusic"
            | "kugou"
            | "kuwo"
            | "yesplaymusic"
            | "youtube-music"
            | "foobar2000"
            | "musicbee"
            | "aimp"
            | "tidal"
            | "qobuz"
            | "amazon-music"
            | "windows-media-player"
            | "lx-music"
            | "vlc"
            | "mpv"
            | "clementine"
            | "strawberry"
            | "audacious"
            | "elisa"
    )
}

pub(crate) fn is_spotify_ad_track(source_app: &str, title: &str, artist: &str) -> bool {
    if source_app != "spotify" {
        return false;
    }
    let title_lower = title.trim().to_ascii_lowercase();
    let artist_empty = artist.trim().is_empty();
    artist_empty && matches!(title_lower.as_str(), "advertisement" | "spotify")
}

fn read_session_state(session: &GlobalSystemMediaTransportControlsSession) -> ObservedMediaState {
    let raw_app_id = session
        .SourceAppUserModelId()
        .map(|s| s.to_string())
        .unwrap_or_default();
    let source_app = normalize_source_app(&raw_app_id);

    let (status, playback_rate) = match session.GetPlaybackInfo() {
        Ok(info) => {
            let status = match info.PlaybackStatus() {
                Ok(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing) => {
                    PlaybackStatus::Playing
                }
                Ok(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused) => {
                    PlaybackStatus::Paused
                }
                _ => PlaybackStatus::Stopped,
            };
            let rate = info
                .PlaybackRate()
                .and_then(|r| r.Value())
                .ok()
                .filter(|r| r.is_finite() && *r > 0.0)
                .unwrap_or(1.0);
            (status, rate)
        }
        Err(_) => (PlaybackStatus::Stopped, 1.0),
    };

    let (position_ms, duration_ms, last_updated_ticks) = match session.GetTimelineProperties() {
        Ok(timeline) => {
            let pos = timeline
                .Position()
                .map(|t| (t.Duration.max(0) / TICKS_PER_MS) as u64)
                .unwrap_or(0);
            let dur = timeline
                .EndTime()
                .map(|t| (t.Duration.max(0) / TICKS_PER_MS) as u64)
                .ok()
                .filter(|&d| d > 0);
            let updated = timeline
                .LastUpdatedTime()
                .map(|dt| dt.UniversalTime)
                .unwrap_or(0);
            (pos, dur, updated)
        }
        Err(_) => (0, None, 0),
    };

    let track = session
        .TryGetMediaPropertiesAsync()
        .and_then(|op| op.join())
        .ok()
        .and_then(|props| {
            let title = props.Title().map(|s| s.to_string()).unwrap_or_default();
            let title = title.trim().to_string();
            if title.is_empty() {
                return None;
            }
            let artist = props
                .Artist()
                .map(|s| s.to_string())
                .unwrap_or_default()
                .trim()
                .to_string();
            let album = props
                .AlbumTitle()
                .map(|s| s.to_string())
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            if is_spotify_ad_track(&source_app, &title, &artist) {
                return None;
            }

            Some(TrackIdentity {
                title,
                artist,
                album,
                duration_ms,
                source_app: source_app.clone(),
            })
        });

    let effective_status = if track.is_none() && source_app == "spotify" {
        PlaybackStatus::Stopped
    } else {
        status
    };

    ObservedMediaState {
        raw_app_id,
        source_app,
        track,
        status: effective_status,
        position_ms,
        playback_rate,
        last_updated_ticks,
    }
}

/// Converts a WinRT `DateTime.UniversalTime` (100ns ticks since 1601-01-01 UTC) into a Unix
/// millisecond timestamp, returning `None` if unset or implausibly far from `now_ms`.
pub(crate) fn winrt_datetime_to_unix_ms(universal_time_ticks: i64, now_ms: i64) -> Option<i64> {
    if universal_time_ticks <= 0 {
        return None;
    }
    let unix_ms = (universal_time_ticks / TICKS_PER_MS).checked_sub(WINDOWS_TO_UNIX_EPOCH_MS)?;
    // Reject bogus epoch-zero timestamps or clocks more than 6 hours out of bounds.
    if unix_ms < 1_577_836_800_000 || unix_ms > now_ms + 5_000 || now_ms - unix_ms > 21_600_000 {
        return None;
    }
    Some(unix_ms)
}

/// Normalizes a Windows AUMID / executable name into a concise lowercase identifier.
pub(crate) fn normalize_source_app(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return "unknown".to_string();
    }
    if lower.contains("spotify") {
        return "spotify".to_string();
    }
    if lower.contains("applemusic")
        || lower.contains("appleinc.applemusic")
        || lower.contains("itunes")
    {
        return "apple-music".to_string();
    }
    if lower.contains("cloudmusic") || lower.contains("netease") {
        return "netease".to_string();
    }
    if lower.contains("qqmusic") {
        return "qqmusic".to_string();
    }
    if lower.contains("kugou") {
        return "kugou".to_string();
    }
    if lower.contains("kwmusic") || lower.contains("kuwo") {
        return "kuwo".to_string();
    }
    if lower.contains("yesplaymusic") {
        return "yesplaymusic".to_string();
    }
    if lower.contains("youtubemusic")
        || lower.contains("youtube-music")
        || lower.contains("ytmdesktop")
    {
        return "youtube-music".to_string();
    }
    if lower.contains("foobar2000") {
        return "foobar2000".to_string();
    }
    if lower.contains("musicbee") {
        return "musicbee".to_string();
    }
    if lower.contains("aimp") {
        return "aimp".to_string();
    }
    if lower.contains("tidal") {
        return "tidal".to_string();
    }
    if lower.contains("qobuz") {
        return "qobuz".to_string();
    }
    if lower.contains("amazonmusic") || lower.contains("amazon music") {
        return "amazon-music".to_string();
    }
    if lower.contains("microsoft.zunemusic") || lower.contains("wmplayer") {
        return "windows-media-player".to_string();
    }
    if lower.contains("lx-music") || lower.contains("lxmusic") {
        return "lx-music".to_string();
    }
    let base = lower
        .rsplit(['\\', '/', '!'])
        .next()
        .unwrap_or(&lower)
        .trim_end_matches(".exe");
    base.to_string()
}

fn is_app_ignored(raw_app_id: &str, ignored_apps: &[String]) -> bool {
    if ignored_apps.is_empty() {
        return false;
    }
    let lower = raw_app_id.to_ascii_lowercase();
    let normalized = normalize_source_app(raw_app_id);
    ignored_apps.iter().any(|pattern| {
        let pat = pattern.trim().to_ascii_lowercase();
        !pat.is_empty() && (lower.contains(&pat) || normalized.contains(&pat))
    })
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

    #[test]
    fn normalizes_windows_aumid_and_exe_names() {
        assert_eq!(
            normalize_source_app("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"),
            "spotify"
        );
        assert_eq!(normalize_source_app("Spotify.exe"), "spotify");
        assert_eq!(normalize_source_app("msedge.exe"), "msedge");
        assert_eq!(normalize_source_app(""), "unknown");
    }

    #[test]
    fn converts_winrt_datetime_and_rejects_invalid_ticks() {
        let now_ms = 1_798_500_000_000_i64;
        let ticks = (now_ms - 12_000 + WINDOWS_TO_UNIX_EPOCH_MS) * TICKS_PER_MS;
        assert_eq!(
            winrt_datetime_to_unix_ms(ticks, now_ms),
            Some(now_ms - 12_000)
        );
        assert_eq!(winrt_datetime_to_unix_ms(0, now_ms), None);
    }

    #[test]
    fn dirty_position_guard_clamps_stale_trailing_position_on_track_switch() {
        let mut guard = DirtyPositionGuard::default();
        let now_ms = 1_798_500_000_000_i64;
        let old_ticks = (now_ms - 3_000 + WINDOWS_TO_UNIX_EPOCH_MS) * TICKS_PER_MS;

        let track_a = TrackIdentity {
            title: "Track A".to_string(),
            artist: "YOASOBI".to_string(),
            album: None,
            duration_ms: Some(240_000),
            source_app: "spotify".to_string(),
        };
        let track_b = TrackIdentity {
            title: "Track B".to_string(),
            artist: "YOASOBI".to_string(),
            album: None,
            duration_ms: Some(210_000),
            source_app: "spotify".to_string(),
        };

        let (p1, _) = guard.sanitize(Some(&track_a), 238_000, old_ticks, now_ms);
        assert_eq!(p1, 238_000);

        // WinRT fires MediaPropertiesChanged for Track B before TimelinePropertiesChanged:
        // same `last_updated_ticks` + old track's trailing 238s position -> must clamp to 0!
        let (p2, ts2) = guard.sanitize(Some(&track_b), 238_000, old_ticks, now_ms + 50);
        assert_eq!(p2, 0);
        assert_eq!(ts2, now_ms + 50);

        // Fresh TimelinePropertiesChanged arrives for Track B -> accepts real position.
        let fresh_ticks = (now_ms + 100 + WINDOWS_TO_UNIX_EPOCH_MS) * TICKS_PER_MS;
        let (p3, _) = guard.sanitize(Some(&track_b), 500, fresh_ticks, now_ms + 120);
        assert_eq!(p3, 500);
    }

    fn make_obs(
        raw_app_id: &str,
        status: PlaybackStatus,
        title: Option<&str>,
    ) -> ObservedMediaState {
        let source_app = normalize_source_app(raw_app_id);
        let track = title.map(|t| TrackIdentity {
            title: t.to_string(),
            artist: "Yorushika".to_string(),
            album: None,
            duration_ms: Some(240_000),
            source_app: source_app.clone(),
        });
        ObservedMediaState {
            raw_app_id: raw_app_id.to_string(),
            source_app,
            track,
            status,
            position_ms: 10_000,
            playback_rate: 1.0,
            last_updated_ticks: 0,
        }
    }

    #[test]
    fn prioritizes_playing_music_then_playing_other_then_idle_music_then_other() {
        let edge_paused = make_obs("msedge.exe", PlaybackStatus::Paused, Some("YouTube Video"));
        let edge_playing = make_obs("msedge.exe", PlaybackStatus::Playing, Some("YouTube Music"));
        let spotify_paused = make_obs("Spotify.exe", PlaybackStatus::Paused, Some("盗作"));
        let spotify_playing = make_obs("Spotify.exe", PlaybackStatus::Playing, Some("盗作"));

        // 1. Playing music app beats playing browser even when browser is Windows' current session.
        let idx = select_best_candidate_index(
            &[edge_playing.clone(), spotify_playing.clone()],
            None,
            Some("msedge.exe"),
        );
        assert_eq!(idx, Some(1));

        // 2. Playing browser beats paused music app.
        let idx = select_best_candidate_index(
            &[spotify_paused.clone(), edge_playing],
            Some("Spotify.exe"),
            Some("Spotify.exe"),
        );
        assert_eq!(idx, Some(1));

        // 3. Paused music app beats paused browser even when browser is Windows' current session.
        let idx =
            select_best_candidate_index(&[edge_paused, spotify_paused], None, Some("msedge.exe"));
        assert_eq!(idx, Some(1));
    }

    #[test]
    fn detects_spotify_ads_and_extended_windows_music_players() {
        assert!(is_spotify_ad_track("spotify", "Advertisement", ""));
        assert!(is_spotify_ad_track("spotify", "Spotify", "  "));
        assert!(!is_spotify_ad_track(
            "spotify",
            "Advertisement",
            "Some Band"
        ));
        assert!(!is_spotify_ad_track("msedge", "Advertisement", ""));

        assert!(is_dedicated_music_player(&normalize_source_app(
            "QQMusic.exe"
        )));
        assert!(is_dedicated_music_player(&normalize_source_app(
            "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"
        )));
        assert!(is_dedicated_music_player(&normalize_source_app(
            "foobar2000.exe"
        )));
        assert!(!is_dedicated_music_player(&normalize_source_app(
            "msedge.exe"
        )));
    }
}
