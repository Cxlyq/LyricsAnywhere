//! Media playback state ingestion, track-change debouncing, and timeline synchronization (M3).
//!
//! Host media APIs (especially Windows SMTC with Spotify) rarely push per-second playback
//! positions; they typically emit a single `(position_ms, captured_at_ms)` anchor on play,
//! pause, seek, or track change. [`MediaSyncEngine`] bridges those sparse updates with
//! high-precision clock interpolation, per-track timing offsets, and binary-search line lookup.

pub mod clock;

use std::sync::{Arc, Mutex};

use lyrics_types::{
    CoreError, CoreResult, ErrorCode, LyricDocument, MediaPlaybackInput, PlaybackStatus,
    SyncSnapshot, TrackIdentity,
};

use crate::lyrics::compute_track_fingerprint;

pub use self::clock::{Clock, MockClock, SystemClock};

/// Default debounce window applied when rapidly skipping between tracks.
pub const DEFAULT_TRACK_DEBOUNCE_MS: u64 = 250;

/// Confirmed track transition emitted after debouncing stabilizes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackTransition {
    /// Logical fingerprint of the newly confirmed track.
    pub track_fingerprint: String,
    /// Metadata of the newly confirmed track.
    pub track: TrackIdentity,
}

/// Result returned by [`MediaSyncEngine::update_media_state`] or [`MediaSyncEngine::tick`].
#[derive(Debug, Clone, PartialEq)]
pub struct SyncStepOutcome {
    /// Present when a new track has stabilized past the debounce window.
    pub track_changed: Option<TrackTransition>,
    /// Current synchronized playback snapshot, if an active track is confirmed.
    pub snapshot: Option<SyncSnapshot>,
}

#[derive(Debug, Clone)]
struct PendingTrack {
    fingerprint: String,
    track: TrackIdentity,
    first_seen_ms: i64,
    latest_input: MediaPlaybackInput,
}

#[derive(Debug)]
struct SyncState {
    active_fingerprint: Option<String>,
    active_track: Option<TrackIdentity>,
    pending_track: Option<PendingTrack>,
    status: PlaybackStatus,
    base_position_ms: u64,
    base_captured_at_ms: i64,
    playback_rate: f64,
    offset_ms: i64,
    active_lyrics: Option<LyricDocument>,
}

impl SyncState {
    fn new() -> Self {
        Self {
            active_fingerprint: None,
            active_track: None,
            pending_track: None,
            status: PlaybackStatus::Stopped,
            base_position_ms: 0,
            base_captured_at_ms: 0,
            playback_rate: 1.0,
            offset_ms: 0,
            active_lyrics: None,
        }
    }
}

/// Thread-safe playback synchronization state machine.
pub struct MediaSyncEngine {
    clock: Arc<dyn Clock>,
    debounce_ms: u64,
    state: Mutex<SyncState>,
}

impl MediaSyncEngine {
    /// Creates a [`MediaSyncEngine`] using [`SystemClock`] and [`DEFAULT_TRACK_DEBOUNCE_MS`].
    pub fn new() -> Self {
        Self::with_clock(Arc::new(SystemClock), DEFAULT_TRACK_DEBOUNCE_MS)
    }

    /// Creates a [`MediaSyncEngine`] with a custom [`Clock`] and track-change debounce duration.
    pub fn with_clock(clock: Arc<dyn Clock>, debounce_ms: u64) -> Self {
        Self {
            clock,
            debounce_ms,
            state: Mutex::new(SyncState::new()),
        }
    }

    /// Ingests a new [`MediaPlaybackInput`] pushed by the host OS media listener.
    pub fn update_media_state(&self, input: MediaPlaybackInput) -> CoreResult<SyncStepOutcome> {
        let now_ms = self.clock.now_ms();
        self.update_media_state_at(input, now_ms)
    }

    /// Deterministic variant of [`Self::update_media_state`] accepting an explicit clock timestamp.
    pub fn update_media_state_at(
        &self,
        input: MediaPlaybackInput,
        now_ms: i64,
    ) -> CoreResult<SyncStepOutcome> {
        let mut st = self.lock_state()?;
        let mut track_changed: Option<TrackTransition> = None;

        match input.track.clone() {
            Some(track) => {
                let fp = compute_track_fingerprint(&track);
                let is_same_as_active = st.active_fingerprint.as_deref() == Some(fp.as_str());

                if is_same_as_active {
                    // Cancel any transient pending skip if player reverted to the active track.
                    st.pending_track = None;
                    st.active_track = Some(track);
                    apply_anchor_update(&mut st, &input);
                } else if st.active_fingerprint.is_none() || self.debounce_ms == 0 {
                    // First track after startup or debounce disabled: commit immediately.
                    track_changed = Some(commit_track(&mut st, fp, track, &input));
                } else {
                    // Debounce rapid track skips.
                    let should_commit = match &mut st.pending_track {
                        Some(pending) if pending.fingerprint == fp => {
                            pending.track = track.clone();
                            pending.latest_input = input.clone();
                            elapsed_non_negative(now_ms, pending.first_seen_ms) >= self.debounce_ms
                        }
                        _ => {
                            st.pending_track = Some(PendingTrack {
                                fingerprint: fp.clone(),
                                track: track.clone(),
                                first_seen_ms: now_ms,
                                latest_input: input.clone(),
                            });
                            false
                        }
                    };

                    if should_commit {
                        if let Some(pending) = st.pending_track.take() {
                            track_changed = Some(commit_track(
                                &mut st,
                                pending.fingerprint,
                                pending.track,
                                &pending.latest_input,
                            ));
                        }
                    }
                }
            }
            None => {
                // Media session stopped or cleared.
                st.pending_track = None;
                st.status = PlaybackStatus::Stopped;
                st.base_position_ms = input.position_ms;
                st.base_captured_at_ms = input.captured_at_ms;
                st.playback_rate = sanitize_rate(input.playback_rate);
            }
        }

        let snapshot = build_snapshot(&st, now_ms);
        Ok(SyncStepOutcome {
            track_changed,
            snapshot,
        })
    }

    /// Evaluates pending track debounce and computes the interpolated [`SyncSnapshot`] at `now`.
    pub fn tick(&self) -> CoreResult<SyncStepOutcome> {
        let now_ms = self.clock.now_ms();
        self.tick_at(now_ms)
    }

    /// Deterministic variant of [`Self::tick`] accepting an explicit clock timestamp.
    pub fn tick_at(&self, now_ms: i64) -> CoreResult<SyncStepOutcome> {
        let mut st = self.lock_state()?;
        let mut track_changed: Option<TrackTransition> = None;

        if let Some(pending) = &st.pending_track {
            if elapsed_non_negative(now_ms, pending.first_seen_ms) >= self.debounce_ms {
                if let Some(matured) = st.pending_track.take() {
                    track_changed = Some(commit_track(
                        &mut st,
                        matured.fingerprint,
                        matured.track,
                        &matured.latest_input,
                    ));
                }
            }
        }

        let snapshot = build_snapshot(&st, now_ms);
        Ok(SyncStepOutcome {
            track_changed,
            snapshot,
        })
    }

    /// Binds a loaded [`LyricDocument`] to the synchronizer.
    ///
    /// Returns `true` if the document matches the currently active track (or no track is active),
    /// and `false` if it belongs to a stale track and was ignored.
    pub fn set_active_lyrics(&self, doc: LyricDocument) -> CoreResult<bool> {
        let mut st = self.lock_state()?;
        if let Some(active_fp) = &st.active_fingerprint {
            if active_fp != &doc.track_fingerprint {
                return Ok(false);
            }
        }
        st.active_lyrics = Some(doc);
        Ok(true)
    }

    /// Sets the active per-track timing offset in milliseconds and returns an updated snapshot.
    pub fn set_offset(&self, offset_ms: i64) -> CoreResult<Option<SyncSnapshot>> {
        let now_ms = self.clock.now_ms();
        let mut st = self.lock_state()?;
        st.offset_ms = offset_ms;
        Ok(build_snapshot(&st, now_ms))
    }

    /// Adjusts the active timing offset by `delta_ms` and returns `(new_offset_ms, snapshot)`.
    pub fn adjust_offset(&self, delta_ms: i64) -> CoreResult<(i64, Option<SyncSnapshot>)> {
        let now_ms = self.clock.now_ms();
        let mut st = self.lock_state()?;
        st.offset_ms = st.offset_ms.saturating_add(delta_ms);
        let new_offset = st.offset_ms;
        Ok((new_offset, build_snapshot(&st, now_ms)))
    }

    /// Returns the currently confirmed track fingerprint, if any.
    pub fn active_track_fingerprint(&self) -> CoreResult<Option<String>> {
        let st = self.lock_state()?;
        Ok(st.active_fingerprint.clone())
    }

    /// Returns the currently active timing offset in milliseconds.
    pub fn current_offset_ms(&self) -> CoreResult<i64> {
        let st = self.lock_state()?;
        Ok(st.offset_ms)
    }

    fn lock_state(&self) -> CoreResult<std::sync::MutexGuard<'_, SyncState>> {
        self.state
            .lock()
            .map_err(|_| CoreError::new(ErrorCode::InternalError, "Media sync state lock poisoned"))
    }
}

impl Default for MediaSyncEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn commit_track(
    st: &mut SyncState,
    fingerprint: String,
    track: TrackIdentity,
    input: &MediaPlaybackInput,
) -> TrackTransition {
    st.active_fingerprint = Some(fingerprint.clone());
    st.active_track = Some(track.clone());
    st.status = input.status;
    st.base_position_ms = input.position_ms;
    st.base_captured_at_ms = input.captured_at_ms;
    st.playback_rate = sanitize_rate(input.playback_rate);
    st.offset_ms = 0;

    // Clear stale lyrics if they belong to a different track.
    if st
        .active_lyrics
        .as_ref()
        .is_some_and(|doc| doc.track_fingerprint != fingerprint)
    {
        st.active_lyrics = None;
    }

    TrackTransition {
        track_fingerprint: fingerprint,
        track,
    }
}

fn apply_anchor_update(st: &mut SyncState, input: &MediaPlaybackInput) {
    // Guard against out-of-order / stale metadata re-broadcasts on the same track & status.
    if input.captured_at_ms < st.base_captured_at_ms && input.status == st.status {
        return;
    }

    st.status = input.status;
    st.base_position_ms = input.position_ms;
    st.base_captured_at_ms = input.captured_at_ms;
    st.playback_rate = sanitize_rate(input.playback_rate);
}

fn sanitize_rate(rate: f64) -> f64 {
    if rate.is_finite() && rate > 0.0 {
        rate
    } else {
        1.0
    }
}

fn elapsed_non_negative(now_ms: i64, earlier_ms: i64) -> u64 {
    u64::try_from(now_ms.saturating_sub(earlier_ms).max(0)).unwrap_or(0)
}

fn compute_effective_position_ms(st: &SyncState, now_ms: i64) -> i64 {
    let base_i64 = i64::try_from(st.base_position_ms).unwrap_or(i64::MAX);
    let interpolated = match st.status {
        PlaybackStatus::Playing => {
            let elapsed = now_ms.saturating_sub(st.base_captured_at_ms).max(0) as f64;
            let delta = (elapsed * st.playback_rate).round() as i64;
            base_i64.saturating_add(delta)
        }
        PlaybackStatus::Paused | PlaybackStatus::Stopped => base_i64,
    };

    interpolated.saturating_add(st.offset_ms)
}

fn build_snapshot(st: &SyncState, now_ms: i64) -> Option<SyncSnapshot> {
    let track_fingerprint = st.active_fingerprint.as_ref()?.clone();
    let effective_pos_ms = compute_effective_position_ms(st, now_ms);
    let track_duration_ms = st.active_track.as_ref().and_then(|t| t.duration_ms);

    let (active_line_index, next_line_index, line_progress) = match &st.active_lyrics {
        Some(doc) if doc.is_synced && !doc.lines.is_empty() => {
            locate_line(doc, effective_pos_ms, track_duration_ms)
        }
        _ => (None, None, 0.0),
    };

    Some(SyncSnapshot {
        track_fingerprint,
        status: st.status,
        current_position_ms: effective_pos_ms,
        active_line_index,
        next_line_index,
        line_progress,
        applied_offset_ms: st.offset_ms,
    })
}

/// Uses binary search (`partition_point`) to locate the active lyric line, upcoming line,
/// and normalized intra-line progress (`0.0..=1.0`).
fn locate_line(
    doc: &LyricDocument,
    effective_pos_ms: i64,
    track_duration_ms: Option<u64>,
) -> (Option<u32>, Option<u32>, f32) {
    let lines = &doc.lines;

    // Before the first lyric line starts (intro).
    if let Some(first_start) = lines[0].start_ms {
        if effective_pos_ms < i64::try_from(first_start).unwrap_or(i64::MAX) {
            return (None, Some(lines[0].index), 0.0);
        }
    }

    // First line whose start_ms > effective_pos_ms.
    let pp = lines.partition_point(|line| {
        line.start_ms
            .map(|s| i64::try_from(s).unwrap_or(i64::MAX) <= effective_pos_ms)
            .unwrap_or(true)
    });

    if pp == 0 {
        return (None, Some(lines[0].index), 0.0);
    }

    let idx = pp - 1;
    let current = &lines[idx];
    let next_index = lines.get(idx + 1).map(|next| next.index);

    let Some(start_ms) = current.start_ms else {
        return (Some(current.index), next_index, 0.0);
    };
    let start_i64 = i64::try_from(start_ms).unwrap_or(i64::MAX);

    // Check if we have entered an instrumental break past `current.end_ms`.
    if let Some(end_ms) = current.end_ms {
        let end_i64 = i64::try_from(end_ms).unwrap_or(i64::MAX);
        if effective_pos_ms >= end_i64 {
            return (None, next_index, 0.0);
        }
        let progress = compute_progress(effective_pos_ms, start_i64, end_i64);
        return (Some(current.index), next_index, progress);
    }

    // Last line without an explicit `end_ms`: fall back to track duration if available.
    let progress = match track_duration_ms {
        Some(dur) if dur > start_ms => {
            let dur_i64 = i64::try_from(dur).unwrap_or(i64::MAX);
            compute_progress(effective_pos_ms, start_i64, dur_i64)
        }
        _ => 0.0,
    };

    (Some(current.index), next_index, progress)
}

fn compute_progress(pos_ms: i64, start_ms: i64, end_ms: i64) -> f32 {
    if end_ms <= start_ms {
        return 0.0;
    }
    let span = (end_ms - start_ms) as f32;
    let into = (pos_ms - start_ms) as f32;
    (into / span).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use crate::lyrics::parse_lyrics;

    use super::*;

    fn sample_track(title: &str, duration_ms: u64) -> TrackIdentity {
        TrackIdentity {
            title: title.to_string(),
            artist: "YOASOBI".to_string(),
            album: Some("THE BOOK".to_string()),
            duration_ms: Some(duration_ms),
            source_app: "spotify".to_string(),
        }
    }

    #[test]
    fn interpolates_sparse_spotify_updates_with_sub_20ms_precision() {
        let clock = Arc::new(MockClock::new(1_000_000));
        let engine = MediaSyncEngine::with_clock(clock.clone(), 250);

        let track = sample_track("夜に駆ける", 60_000);
        let fp = compute_track_fingerprint(&track);
        let lrc = "\
[00:10.00]沈むように溶けてゆくように
[00:14.00]二人だけの空が広がる夜に
[00:18.00]
[00:25.00]さよならだけだった
";
        let doc = parse_lyrics(lrc, &fp, "lrclib").expect("parse test LRC");

        // Initial play anchor at t=1_000_000, position=8_000ms (intro).
        let out = engine
            .update_media_state(MediaPlaybackInput {
                track: Some(track.clone()),
                status: PlaybackStatus::Playing,
                position_ms: 8_000,
                playback_rate: 1.0,
                captured_at_ms: 1_000_000,
            })
            .expect("initial update");
        assert!(out.track_changed.is_some());
        assert!(engine.set_active_lyrics(doc).expect("bind lyrics"));

        // Advance clock by 4_000ms (no new SMTC updates from Spotify!) -> position = 12_000ms.
        // Line 0 spans [10_000, 14_000) so progress must be exactly 0.50 (error 0ms < 20ms).
        clock.advance(4_000);
        let snap = engine
            .tick()
            .expect("tick at 12s")
            .snapshot
            .expect("snapshot present");
        assert_eq!(snap.current_position_ms, 12_000);
        assert_eq!(snap.active_line_index, Some(0));
        assert_eq!(snap.next_line_index, Some(1));
        assert!((snap.line_progress - 0.5).abs() < 0.001);

        // Advance another 7_000ms -> position = 19_000ms (inside instrumental break [18s, 25s)).
        clock.advance(7_000);
        let gap = engine
            .tick()
            .expect("tick in instrumental gap")
            .snapshot
            .expect("snapshot present");
        assert_eq!(gap.current_position_ms, 19_000);
        assert_eq!(gap.active_line_index, None);
        assert_eq!(gap.next_line_index, Some(2));
        assert_eq!(gap.line_progress, 0.0);

        // Pause at 19_000ms and advance wall clock 10s -> position must stay frozen!
        engine
            .update_media_state(MediaPlaybackInput {
                track: Some(track.clone()),
                status: PlaybackStatus::Paused,
                position_ms: 19_000,
                playback_rate: 1.0,
                captured_at_ms: clock.now_ms(),
            })
            .expect("pause update");
        clock.advance(10_000);
        let paused = engine
            .tick()
            .expect("tick while paused")
            .snapshot
            .expect("snapshot");
        assert_eq!(paused.status, PlaybackStatus::Paused);
        assert_eq!(paused.current_position_ms, 19_000);

        // Seek forward to 25_000ms at 1.5x playback speed and advance 2_000ms -> 28_000ms.
        engine
            .update_media_state(MediaPlaybackInput {
                track: Some(track),
                status: PlaybackStatus::Playing,
                position_ms: 25_000,
                playback_rate: 1.5,
                captured_at_ms: clock.now_ms(),
            })
            .expect("seek + 1.5x update");
        clock.advance(2_000);
        let fast = engine
            .tick()
            .expect("tick at 1.5x")
            .snapshot
            .expect("snapshot");
        assert_eq!(fast.current_position_ms, 28_000);
        assert_eq!(fast.active_line_index, Some(2));
        assert_eq!(fast.next_line_index, None);
    }

    #[test]
    fn debounces_rapid_track_skips_and_ignores_stale_anchor_timestamps() {
        let clock = Arc::new(MockClock::new(10_000));
        let engine = MediaSyncEngine::with_clock(clock.clone(), 300);

        let track_a = sample_track("Track A", 180_000);
        let track_b = sample_track("Track B", 180_000);
        let track_c = sample_track("Track C", 180_000);

        // First track commits immediately.
        let r0 = engine
            .update_media_state(MediaPlaybackInput {
                track: Some(track_a.clone()),
                status: PlaybackStatus::Playing,
                position_ms: 5_000,
                playback_rate: 1.0,
                captured_at_ms: 10_000,
            })
            .expect("track A");
        assert!(r0.track_changed.is_some());

        // Stale older broadcast on Track A must be ignored.
        engine
            .update_media_state(MediaPlaybackInput {
                track: Some(track_a),
                status: PlaybackStatus::Playing,
                position_ms: 1_000,
                playback_rate: 1.0,
                captured_at_ms: 9_000,
            })
            .expect("stale update ignored");
        assert_eq!(
            engine
                .tick()
                .expect("tick")
                .snapshot
                .expect("snap")
                .current_position_ms,
            5_000
        );

        // User skips rapidly: Track B at +100ms, then Track C at +200ms (both within 300ms debounce).
        clock.advance(100);
        let r_b = engine
            .update_media_state(MediaPlaybackInput {
                track: Some(track_b),
                status: PlaybackStatus::Playing,
                position_ms: 0,
                playback_rate: 1.0,
                captured_at_ms: clock.now_ms(),
            })
            .expect("skip to B");
        assert!(r_b.track_changed.is_none());

        clock.advance(100);
        let r_c = engine
            .update_media_state(MediaPlaybackInput {
                track: Some(track_c.clone()),
                status: PlaybackStatus::Playing,
                position_ms: 0,
                playback_rate: 1.0,
                captured_at_ms: clock.now_ms(),
            })
            .expect("skip to C");
        assert!(r_c.track_changed.is_none());

        // Advance 250ms (< 300ms since Track C first seen): still pending.
        clock.advance(250);
        assert!(engine
            .tick()
            .expect("before debounce")
            .track_changed
            .is_none());

        // Advance 60ms (total 310ms >= 300ms): Track C commits cleanly; Track B was never emitted!
        clock.advance(60);
        let matured = engine.tick().expect("after debounce");
        let changed = matured
            .track_changed
            .expect("Track C should now be confirmed");
        assert_eq!(changed.track.title, track_c.title);
    }

    #[test]
    fn offset_adjustment_shifts_active_line_immediately() {
        let clock = Arc::new(MockClock::new(50_000));
        let engine = MediaSyncEngine::with_clock(clock, 0);

        let track = sample_track("Lemon", 250_000);
        let fp = compute_track_fingerprint(&track);
        let doc = parse_lyrics("[00:10.00]Line 0\n[00:15.00]Line 1", &fp, "lrclib").expect("lrc");

        engine
            .update_media_state(MediaPlaybackInput {
                track: Some(track),
                status: PlaybackStatus::Playing,
                position_ms: 14_800,
                playback_rate: 1.0,
                captured_at_ms: 50_000,
            })
            .expect("update");
        engine.set_active_lyrics(doc).expect("set lyrics");

        // At 14_800ms, active line is 0.
        assert_eq!(
            engine
                .tick()
                .expect("tick")
                .snapshot
                .expect("s")
                .active_line_index,
            Some(0)
        );

        // Shift lyrics earlier by +400ms -> effective position = 15_200ms -> active line becomes 1.
        let (new_offset, snap) = engine.adjust_offset(400).expect("adjust offset");
        assert_eq!(new_offset, 400);
        let snap = snap.expect("snapshot");
        assert_eq!(snap.applied_offset_ms, 400);
        assert_eq!(snap.current_position_ms, 15_200);
        assert_eq!(snap.active_line_index, Some(1));
    }
}
