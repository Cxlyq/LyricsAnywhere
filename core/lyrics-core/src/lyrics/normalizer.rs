//! Track metadata normalization, fingerprinting, and script/language heuristics.
//!
//! Streaming players (especially Spotify) frequently append edition tags such as
//! `- Remastered 2023`, `(feat. ...)`, `(From "THE FIRST TAKE")`, or mix fullwidth
//! CJK punctuation with ASCII. Normalizing these before hashing and querying greatly
//! improves cache hit rates and LRCLIB search accuracy.

use lyrics_types::{LyricLine, TrackIdentity};
use sha2::{Digest, Sha256};

/// Noise keywords commonly found inside bracketed or hyphen-separated streaming suffixes.
const NOISE_KEYWORDS: &[&str] = &[
    "remaster",
    "remastered",
    "radio edit",
    "single version",
    "album version",
    "original soundtrack",
    "official audio",
    "official video",
    "official mv",
    "music video",
    "lyric video",
    "feat.",
    "feat ",
    "ft.",
    "ft ",
    "featuring ",
    "with ",
    "the first take",
    "from \"the first take\"",
    "tv size",
    "short ver",
    "full ver",
    "deluxe",
    "bonus track",
    "mono",
    "stereo",
];

/// Converts fullwidth ASCII / CJK whitespace / smart quotes to normalized halfwidth forms
/// and collapses consecutive whitespace.
pub fn normalize_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_space = true;

    for ch in input.chars() {
        let mapped = match ch {
            // Ideographic fullwidth space and common Unicode spaces.
            '\u{3000}' | '\u{00A0}' | '\t' | '\r' | '\n' => ' ',
            // Fullwidth ASCII printable range (！..～ -> !..~).
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(ch as u32 - 0xFEE0).unwrap_or(ch),
            // Smart quotes and dashes.
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201C}' | '\u{201D}' => '"',
            '\u{2010}' | '\u{2011}' | '\u{2013}' | '\u{2014}' | '\u{2212}' => '-',
            '\u{301C}' => '~',
            other => other,
        };

        if mapped == ' ' {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(mapped);
            prev_space = false;
        }
    }

    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Cleans a raw track title by normalizing fullwidth characters and stripping noisy
/// streaming edition suffixes (`- Remastered`, `(feat. ...)`, `[Official Audio]`, etc.).
///
/// Falls back to the normalized original title if stripping would yield an empty string.
pub fn clean_title(raw_title: &str) -> String {
    let normalized = normalize_text(raw_title);
    if normalized.is_empty() {
        return normalized;
    }

    let without_brackets = strip_noisy_brackets(&normalized);
    let without_dash = strip_noisy_dash_suffix(&without_brackets);
    let without_feat = strip_inline_feat(&without_dash);
    let final_title = normalize_text(&without_feat);

    if final_title.is_empty() {
        normalized
    } else {
        final_title
    }
}

/// Cleans a raw artist field and extracts the primary artist name for fuzzy fallback queries.
pub fn clean_artist(raw_artist: &str) -> String {
    let normalized = normalize_text(raw_artist);
    if normalized.is_empty() {
        return normalized;
    }

    let without_feat = strip_inline_feat(&normalized);
    let primary = split_primary_artist(&without_feat);
    let cleaned = normalize_text(primary);
    if cleaned.is_empty() {
        normalized
    } else {
        cleaned
    }
}

/// Computes a deterministic, cross-player logical fingerprint for a [`TrackIdentity`].
///
/// Duration is intentionally excluded from the fingerprint because desktop and mobile
/// players often report durations differing by 100–500ms (or omit it altogether).
pub fn compute_track_fingerprint(track: &TrackIdentity) -> String {
    let artist = clean_artist(&track.artist).to_lowercase();
    let title = clean_title(&track.title).to_lowercase();
    let payload = format!("v1:{artist}\0{title}");
    sha256_hex(payload.as_bytes())
}

/// Computes a stable content ID for a lyrics document so annotations, translations,
/// and LLM explanations cache strictly against identical lyric content.
pub fn compute_content_id(source_provider: &str, raw_content: &str) -> String {
    let normalized_provider = source_provider.trim().to_lowercase();
    let payload = format!("v1:{normalized_provider}\0{}", raw_content.trim());
    sha256_hex(payload.as_bytes())
}

/// Heuristically detects the primary script/language of parsed lyric lines.
///
/// Used to support automatic Japanese dictionary loading (`auto_load_on_japanese_track`)
/// and graceful degradation on non-Japanese songs.
pub fn detect_language_hint(lines: &[LyricLine]) -> Option<String> {
    let mut kana_count: usize = 0;
    let mut hangul_count: usize = 0;
    let mut cjk_count: usize = 0;
    let mut latin_count: usize = 0;

    for line in lines {
        for ch in line.text.chars() {
            match ch {
                '\u{3040}'..='\u{309F}' | '\u{30A0}'..='\u{30FF}' | '\u{FF66}'..='\u{FF9D}' => {
                    kana_count += 1;
                }
                '\u{AC00}'..='\u{D7AF}' | '\u{1100}'..='\u{11FF}' => {
                    hangul_count += 1;
                }
                '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}' => {
                    cjk_count += 1;
                }
                'A'..='Z' | 'a'..='z' => {
                    latin_count += 1;
                }
                _ => {}
            }
        }
    }

    if kana_count >= 3 || (kana_count > 0 && kana_count + cjk_count >= latin_count / 3) {
        Some("ja".to_string())
    } else if hangul_count >= 3 {
        Some("ko".to_string())
    } else if cjk_count >= 3 {
        Some("zh".to_string())
    } else if latin_count >= 3 {
        Some("en".to_string())
    } else {
        None
    }
}

/// Returns `true` if `text` contains any Japanese Hiragana or Katakana characters.
pub fn contains_japanese_kana(text: &str) -> bool {
    text.chars().any(|ch| {
        matches!(
            ch,
            '\u{3040}'..='\u{309F}' | '\u{30A0}'..='\u{30FF}' | '\u{FF66}'..='\u{FF9D}'
        )
    })
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn strip_noisy_brackets(input: &str) -> String {
    let mut result = input.to_string();
    for (open, close) in [('(', ')'), ('[', ']'), ('\u{3010}', '\u{3011}')] {
        result = strip_bracket_pair(&result, open, close);
    }
    result
}

fn strip_bracket_pair(input: &str, open: char, close: char) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.char_indices().peekable();

    while let Some((idx, ch)) = chars.next() {
        if ch == open {
            let mut depth = 1usize;
            let mut end_idx = None;
            for (inner_idx, inner_ch) in chars.by_ref() {
                if inner_ch == open {
                    depth += 1;
                } else if inner_ch == close {
                    depth -= 1;
                    if depth == 0 {
                        end_idx = Some(inner_idx);
                        break;
                    }
                }
            }

            if let Some(close_idx) = end_idx {
                let inner_slice = &input[idx + open.len_utf8()..close_idx];
                if open == '\u{3010}' || is_noisy_segment(inner_slice) {
                    continue;
                }
                out.push_str(&input[idx..close_idx + close.len_utf8()]);
            } else {
                out.push_str(&input[idx..]);
                break;
            }
        } else {
            out.push(ch);
        }
    }

    out
}

fn strip_noisy_dash_suffix(input: &str) -> String {
    let mut current = input.trim();
    while let Some((head, tail)) = current.rsplit_once(" - ") {
        if is_noisy_segment(tail) {
            current = head.trim();
        } else {
            break;
        }
    }
    current.to_string()
}

fn strip_inline_feat(input: &str) -> String {
    let lower = input.to_lowercase();
    for marker in [" feat. ", " feat ", " ft. ", " ft ", " featuring "] {
        if let Some(pos) = lower.find(marker) {
            if pos > 0 {
                return input[..pos].trim().to_string();
            }
        }
    }
    input.to_string()
}

fn split_primary_artist(input: &str) -> &str {
    for sep in [", ", " & ", " / ", " x ", " X ", "; "] {
        if let Some((first, _)) = input.split_once(sep) {
            if !first.trim().is_empty() {
                return first.trim();
            }
        }
    }
    input.trim()
}

fn is_noisy_segment(segment: &str) -> bool {
    let lower = segment.trim().to_lowercase();
    if lower.is_empty() {
        return true;
    }
    NOISE_KEYWORDS.iter().any(|kw| lower.contains(kw))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_fullwidth_characters_and_strips_streaming_noise() {
        assert_eq!(clean_title("Ｌｅｍｏｎ　（Remastered 2023）"), "Lemon");
        assert_eq!(
            clean_title("夜に駆ける - From \"THE FIRST TAKE\""),
            "夜に駆ける"
        );
        assert_eq!(
            clean_title("アイドル (feat. 初音ミク) - Radio Edit"),
            "アイドル"
        );
        // Meaningful parenthetical subtitles must be preserved.
        assert_eq!(
            clean_title("打上花火 (Uchiage Hanabi)"),
            "打上花火 (Uchiage Hanabi)"
        );
    }

    #[test]
    fn extracts_primary_artist_and_produces_stable_fingerprint() {
        assert_eq!(clean_artist("米津玄師, 菅田将暉"), "米津玄師");
        assert_eq!(clean_artist("YOASOBI feat. ikura"), "YOASOBI");

        let desktop_track = TrackIdentity {
            title: "夜に駆ける - Remastered 2024".to_string(),
            artist: "ＹＯＡＳＯＢＩ".to_string(),
            album: Some("THE BOOK".to_string()),
            duration_ms: Some(261_000),
            source_app: "spotify".to_string(),
        };
        let android_track = TrackIdentity {
            title: "夜に駆ける".to_string(),
            artist: "yoasobi".to_string(),
            album: None,
            duration_ms: Some(261_340),
            source_app: "com.spotify.music".to_string(),
        };

        assert_eq!(
            compute_track_fingerprint(&desktop_track),
            compute_track_fingerprint(&android_track)
        );
    }

    #[test]
    fn detects_japanese_and_english_language_hints() {
        let ja_lines = vec![LyricLine {
            index: 0,
            start_ms: Some(0),
            end_ms: None,
            text: "沈むように溶けてゆくように".to_string(),
            embedded_translation: None,
            words: None,
        }];
        assert_eq!(detect_language_hint(&ja_lines).as_deref(), Some("ja"));

        let en_lines = vec![LyricLine {
            index: 0,
            start_ms: Some(0),
            end_ms: None,
            text: "Hello from the other side".to_string(),
            embedded_translation: None,
            words: None,
        }];
        assert_eq!(detect_language_hint(&en_lines).as_deref(), Some("en"));
    }
}
