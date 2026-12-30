//! Comprehensive LRC, enhanced word-level LRC, dual-language LRC, and plain-text parser.

use lyrics_types::{
    CoreError, CoreResult, ErrorCode, LyricDocument, LyricLine, LyricsPreviewResult, WordTiming,
};

use crate::lyrics::normalizer::{compute_content_id, detect_language_hint};

/// Internal timeline entry parsed before merging dual-language lines and computing `end_ms`.
#[derive(Debug, Clone)]
struct RawTimedEntry {
    start_ms: u64,
    seq: usize,
    text: String,
    words: Option<Vec<WordTiming>>,
}

/// Parses raw synced LRC or plain lyrics text into a canonical [`LyricDocument`].
///
/// Supported features:
/// - Standard `[mm:ss.xx]`, `[mm:ss.xxx]`, `[mm:ss:xx]`, and `[mm:ss]` tags
/// - Multiple timestamps per line (`[00:12.34][01:23.45]chorus`)
/// - Embedded `[offset:+/-ms]` metadata tag
/// - Enhanced word-level `<mm:ss.xx>` karaoke timings
/// - Dual-language same-timestamp merging (second line populates `embedded_translation`)
/// - Instrumental break markers (empty timestamp lines close the previous line's `end_ms`)
/// - Automatic plain-text fallback (`is_synced = false`) when no timestamps are present
pub fn parse_lyrics(
    raw_content: &str,
    track_fingerprint: &str,
    source_provider: &str,
) -> CoreResult<LyricDocument> {
    let trimmed = raw_content.trim();
    if trimmed.is_empty() {
        return Err(CoreError::new(
            ErrorCode::LyricsParseError,
            "Lyrics content is empty",
        ));
    }

    let mut lrc_offset_ms: i64 = 0;
    let mut timed_entries: Vec<RawTimedEntry> = Vec::new();
    let mut plain_lines: Vec<String> = Vec::new();
    let mut seq_counter: usize = 0;

    for raw_line in raw_content.lines() {
        let line = raw_line.trim_end_matches('\r').trim();
        if line.is_empty() {
            continue;
        }

        if let Some(offset_val) = parse_offset_tag(line) {
            lrc_offset_ms = offset_val;
            continue;
        }

        let (timestamps, remainder) = extract_leading_timestamps(line);
        if timestamps.is_empty() {
            // Skip pure LRC metadata header tags such as [ar:...], [ti:...], [al:...], [by:...].
            if is_metadata_tag_line(line) {
                continue;
            }
            plain_lines.push(line.to_string());
            continue;
        }

        let (clean_text, words) = parse_inline_word_timings(remainder, lrc_offset_ms);
        for raw_ts in timestamps {
            let adjusted = apply_lrc_offset(raw_ts, lrc_offset_ms);
            timed_entries.push(RawTimedEntry {
                start_ms: adjusted,
                seq: seq_counter,
                text: clean_text.clone(),
                words: words.clone(),
            });
            seq_counter += 1;
        }
    }

    let (is_synced, lines) = if !timed_entries.is_empty() {
        (true, build_synced_lines(timed_entries))
    } else if !plain_lines.is_empty() {
        let lines = plain_lines
            .into_iter()
            .enumerate()
            .map(|(i, text)| LyricLine {
                index: u32::try_from(i).unwrap_or(u32::MAX),
                start_ms: None,
                end_ms: None,
                text,
                embedded_translation: None,
                words: None,
            })
            .collect();
        (false, lines)
    } else {
        return Err(CoreError::new(
            ErrorCode::LyricsParseError,
            "Lyrics content contains only metadata tags without lyric lines",
        ));
    };

    let language_hint = detect_language_hint(&lines);
    let id = compute_content_id(source_provider, trimmed);

    Ok(LyricDocument {
        id,
        track_fingerprint: track_fingerprint.to_string(),
        source_provider: source_provider.to_string(),
        is_synced,
        lines,
        raw_lrc: Some(raw_content.to_string()),
        language_hint,
    })
}

/// Extracts optional `[ti:...]` (title) and `[ar:...]` (artist) metadata tags from raw LRC text.
pub fn extract_lrc_metadata(raw_content: &str) -> (Option<String>, Option<String>) {
    let mut title = None;
    let mut artist = None;

    for raw_line in raw_content.lines() {
        let line = raw_line.trim_end_matches('\r').trim();
        if !line.starts_with('[') || !line.ends_with(']') {
            continue;
        }
        let inner = &line[1..line.len() - 1];
        let Some((tag, value)) = inner.split_once(':') else {
            continue;
        };
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        match tag.trim().to_ascii_lowercase().as_str() {
            "ti" if title.is_none() => title = Some(value.to_string()),
            "ar" if artist.is_none() => artist = Some(value.to_string()),
            _ => {}
        }
    }

    (title, artist)
}

/// Dry-run parses raw `.lrc` or plain text lyrics and returns a structured validation preview.
pub fn preview_lyrics(raw_content: &str) -> CoreResult<LyricsPreviewResult> {
    let doc = parse_lyrics(raw_content, "preview", "manual")?;
    let (detected_title, detected_artist) = extract_lrc_metadata(raw_content);
    let line_count = u32::try_from(doc.lines.len()).unwrap_or(u32::MAX);
    let sample_lines = doc.lines.into_iter().take(5).collect();

    Ok(LyricsPreviewResult {
        is_synced: doc.is_synced,
        line_count,
        language_hint: doc.language_hint,
        detected_title,
        detected_artist,
        sample_lines,
    })
}

fn build_synced_lines(mut entries: Vec<RawTimedEntry>) -> Vec<LyricLine> {
    entries.sort_by_key(|e| (e.start_ms, e.seq));

    let mut lines: Vec<LyricLine> = Vec::with_capacity(entries.len());

    for entry in entries {
        let text = entry.text.trim();
        if text.is_empty() {
            // Empty timestamp line marks the end of the preceding lyric (instrumental break).
            if let Some(prev) = lines.last_mut() {
                if prev.end_ms.is_none() && prev.start_ms.is_some_and(|s| entry.start_ms > s) {
                    prev.end_ms = Some(entry.start_ms);
                }
            }
            continue;
        }

        // Merge dual-language lines sharing the exact same start timestamp.
        if let Some(prev) = lines.last_mut() {
            if prev.start_ms == Some(entry.start_ms) && prev.embedded_translation.is_none() {
                prev.embedded_translation = Some(text.to_string());
                continue;
            }
        }

        lines.push(LyricLine {
            index: 0,
            start_ms: Some(entry.start_ms),
            end_ms: None,
            text: text.to_string(),
            embedded_translation: None,
            words: entry.words,
        });
    }

    // Re-assign sequential indices and infer missing `end_ms` from the next line's `start_ms`.
    for i in 0..lines.len() {
        lines[i].index = u32::try_from(i).unwrap_or(u32::MAX);
        if lines[i].end_ms.is_none() {
            if let Some(next_start) = lines.get(i + 1).and_then(|next| next.start_ms) {
                if lines[i].start_ms.is_some_and(|s| next_start > s) {
                    lines[i].end_ms = Some(next_start);
                }
            }
        }
    }

    lines
}

fn extract_leading_timestamps(mut rest: &str) -> (Vec<u64>, &str) {
    let mut timestamps = Vec::new();
    while rest.starts_with('[') {
        let Some(close_idx) = rest.find(']') else {
            break;
        };
        let inside = &rest[1..close_idx];
        let Some(ms) = parse_timestamp_ms(inside) else {
            break;
        };
        timestamps.push(ms);
        rest = &rest[close_idx + 1..];
    }
    (timestamps, rest.trim())
}

fn parse_inline_word_timings(text: &str, lrc_offset_ms: i64) -> (String, Option<Vec<WordTiming>>) {
    if !text.contains('<') {
        return (text.to_string(), None);
    }

    let mut segments: Vec<(u64, String)> = Vec::new();
    let mut plain_buf = String::with_capacity(text.len());
    let mut cursor = text;
    let mut active_ts: Option<u64> = None;

    while let Some(open_idx) = cursor.find('<') {
        let before = &cursor[..open_idx];
        if !before.is_empty() {
            plain_buf.push_str(before);
            if let Some(ts) = active_ts {
                append_word_segment(&mut segments, ts, before);
            }
        }

        let after_open = &cursor[open_idx + 1..];
        let Some(close_idx) = after_open.find('>') else {
            let tail = &cursor[open_idx..];
            plain_buf.push_str(tail);
            if let Some(ts) = active_ts {
                append_word_segment(&mut segments, ts, tail);
            }
            cursor = "";
            break;
        };

        let tag_body = &after_open[..close_idx];
        if let Some(ms) = parse_timestamp_ms(tag_body) {
            active_ts = Some(apply_lrc_offset(ms, lrc_offset_ms));
            cursor = &after_open[close_idx + 1..];
        } else {
            // Not a valid timestamp tag; consume only the literal `<` so any subsequent
            // `<mm:ss.xx>` tag in the remainder of the line is still parsed properly.
            plain_buf.push('<');
            if let Some(ts) = active_ts {
                append_word_segment(&mut segments, ts, "<");
            }
            cursor = after_open;
        }
    }

    if !cursor.is_empty() {
        plain_buf.push_str(cursor);
        if let Some(ts) = active_ts {
            append_word_segment(&mut segments, ts, cursor);
        }
    }

    if segments.is_empty() {
        return (text.to_string(), None);
    }

    let mut words: Vec<WordTiming> = Vec::with_capacity(segments.len());
    for i in 0..segments.len() {
        let (start_ms, ref word_text) = segments[i];
        let end_ms = segments
            .get(i + 1)
            .map(|(next_ms, _)| *next_ms)
            .filter(|&next| next > start_ms);
        words.push(WordTiming {
            start_ms,
            end_ms,
            text: word_text.clone(),
        });
    }

    (plain_buf.trim().to_string(), Some(words))
}

fn append_word_segment(segments: &mut Vec<(u64, String)>, ts: u64, chunk: &str) {
    if chunk.is_empty() {
        return;
    }
    if let Some((last_ts, last_text)) = segments.last_mut() {
        if *last_ts == ts {
            last_text.push_str(chunk);
            return;
        }
    }
    segments.push((ts, chunk.to_string()));
}

/// Parses `[mm:ss.xx]`, `[mm:ss.xxx]`, `[mm:ss:xx]`, or `[mm:ss]` inner text into milliseconds.
pub(crate) fn parse_timestamp_ms(inner: &str) -> Option<u64> {
    let trimmed = inner.trim();
    let (min_part, rest) = trimmed.split_once(':')?;
    if min_part.is_empty() || !min_part.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let minutes: u64 = min_part.parse().ok()?;

    let (sec_part, frac_part) = if let Some((s, f)) = rest.split_once('.') {
        (s, Some(f))
    } else if let Some((s, f)) = rest.split_once(':') {
        (s, Some(f))
    } else {
        (rest, None)
    };

    if sec_part.is_empty() || !sec_part.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let seconds: u64 = sec_part.parse().ok()?;
    if seconds >= 60 {
        return None;
    }

    let millis: u64 = match frac_part {
        None => 0,
        Some(f) => {
            if f.is_empty() || !f.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            match f.len() {
                1 => f.parse::<u64>().ok()? * 100,
                2 => f.parse::<u64>().ok()? * 10,
                3 => f.parse::<u64>().ok()?,
                _ => f[..3].parse::<u64>().ok()?,
            }
        }
    };

    minutes
        .checked_mul(60_000)?
        .checked_add(seconds.checked_mul(1_000)?)?
        .checked_add(millis)
}

fn parse_offset_tag(line: &str) -> Option<i64> {
    let inner = line.strip_prefix('[')?.strip_suffix(']')?;
    let (key, val) = inner.split_once(':')?;
    if key.trim().eq_ignore_ascii_case("offset") {
        val.trim().parse::<i64>().ok()
    } else {
        None
    }
}

fn is_metadata_tag_line(line: &str) -> bool {
    let Some(inner) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
        return false;
    };
    let Some((key, _)) = inner.split_once(':') else {
        return false;
    };
    let k = key.trim();
    !k.is_empty() && k.chars().all(|c| c.is_ascii_alphabetic())
}

/// Applies the LRC `[offset:ms]` tag. Per LRC convention, a positive `[offset:+500]`
/// shifts timestamps earlier (subtracts from line timestamps, clamped at 0).
fn apply_lrc_offset(timestamp_ms: u64, lrc_offset_ms: i64) -> u64 {
    let signed = i64::try_from(timestamp_ms).unwrap_or(i64::MAX);
    let adjusted = signed.saturating_sub(lrc_offset_ms);
    u64::try_from(adjusted.max(0)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_and_multi_timestamp_lrc_with_instrumental_break() {
        let lrc = "\
[ti:夜に駆ける]
[ar:YOASOBI]
[00:12.34][01:05.50]沈むように溶けてゆくように
[00:16.00]二人だけの空が広がる夜に
[00:20.50]
";

        let doc = parse_lyrics(lrc, "fp-1", "lrclib").expect("parse LRC");
        assert!(doc.is_synced);
        assert_eq!(doc.language_hint.as_deref(), Some("ja"));
        assert_eq!(doc.lines.len(), 3);

        assert_eq!(doc.lines[0].start_ms, Some(12_340));
        assert_eq!(doc.lines[0].end_ms, Some(16_000));
        assert_eq!(doc.lines[0].text, "沈むように溶けてゆくように");

        assert_eq!(doc.lines[1].start_ms, Some(16_000));
        assert_eq!(doc.lines[1].end_ms, Some(20_500));

        assert_eq!(doc.lines[2].start_ms, Some(65_500));
        assert_eq!(doc.lines[2].text, "沈むように溶けてゆくように");
    }

    #[test]
    fn merges_dual_language_same_timestamp_lines() {
        let lrc = "\
[00:10.00]さよならだけだった
[00:10.00]留下的只有那句再见
[00:14.250]その一言で全てが分かった
[00:14.250]仅凭那一句话便明白了一切
";
        let doc = parse_lyrics(lrc, "fp-dual", "manual").expect("parse dual LRC");
        assert_eq!(doc.lines.len(), 2);
        assert_eq!(doc.lines[0].text, "さよならだけだった");
        assert_eq!(
            doc.lines[0].embedded_translation.as_deref(),
            Some("留下的只有那句再见")
        );
        assert_eq!(doc.lines[1].start_ms, Some(14_250));
        assert_eq!(
            doc.lines[1].embedded_translation.as_deref(),
            Some("仅凭那一句话便明白了一切")
        );
    }

    #[test]
    fn parses_enhanced_word_level_lrc_and_offset_tag() {
        let lrc = "\
[offset:+500]
[00:02.00]<00:02.00>夢<00:02.50>ならば<00:03.20>どれほど
";
        let doc = parse_lyrics(lrc, "fp-word", "manual").expect("parse enhanced LRC");
        assert_eq!(doc.lines.len(), 1);
        let line = &doc.lines[0];
        assert_eq!(line.start_ms, Some(1_500));
        assert_eq!(line.text, "夢ならばどれほど");

        let words = line.words.as_ref().expect("word timings present");
        assert_eq!(words.len(), 3);
        assert_eq!(words[0].start_ms, 1_500);
        assert_eq!(words[0].end_ms, Some(2_000));
        assert_eq!(words[0].text, "夢");
        assert_eq!(words[1].start_ms, 2_000);
        assert_eq!(words[1].end_ms, Some(2_700));
        assert_eq!(words[2].start_ms, 2_700);
        assert_eq!(words[2].end_ms, None);
    }

    #[test]
    fn preserves_literal_angle_brackets_inside_enhanced_word_lrc() {
        let lrc = "\
[00:08.00]<00:08.00>Love <3 <00:09.00>you
[00:10.00]<00:10.00>Play <music> <00:11.00>now <3
";
        let doc = parse_lyrics(lrc, "fp-angle-words", "manual")
            .expect("parse enhanced LRC with literal angle brackets");
        assert_eq!(doc.lines.len(), 2);

        // Line 1: unclosed `<3` before `<00:09.00>` must not swallow `<00:09.00>` or split words.
        let line0 = &doc.lines[0];
        assert_eq!(line0.text, "Love <3 you");
        let words0 = line0.words.as_ref().expect("line 0 words present");
        assert_eq!(words0.len(), 2);
        assert_eq!(words0[0].start_ms, 8_000);
        assert_eq!(words0[0].end_ms, Some(9_000));
        assert_eq!(words0[0].text, "Love <3 ");
        assert_eq!(words0[1].start_ms, 9_000);
        assert_eq!(words0[1].end_ms, None);
        assert_eq!(words0[1].text, "you");

        // Line 2: paired non-timestamp `<music>` and trailing unclosed `<3` are preserved in words.
        let line1 = &doc.lines[1];
        assert_eq!(line1.text, "Play <music> now <3");
        let words1 = line1.words.as_ref().expect("line 1 words present");
        assert_eq!(words1.len(), 2);
        assert_eq!(words1[0].start_ms, 10_000);
        assert_eq!(words1[0].end_ms, Some(11_000));
        assert_eq!(words1[0].text, "Play <music> ");
        assert_eq!(words1[1].start_ms, 11_000);
        assert_eq!(words1[1].end_ms, None);
        assert_eq!(words1[1].text, "now <3");
    }

    #[test]
    fn falls_back_to_unsynced_plain_lyrics() {
        let plain = "梦ならばどれほどよかったでしょう\n未だにあなたのことを夢にみる";
        let doc = parse_lyrics(plain, "fp-plain", "lrclib").expect("parse plain text");
        assert!(!doc.is_synced);
        assert_eq!(doc.lines.len(), 2);
        assert_eq!(doc.lines[0].start_ms, None);
    }
}
