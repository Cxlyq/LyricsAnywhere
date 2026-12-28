//! Kanji-to-Furigana alignment splitting okurigana away from Kanji spans.
//!
//! Guarantees the strict invariant that concatenating `segment.surface` across all
//! returned [`RubySegment`]s always reproduces the exact input `surface`.

use lyrics_types::{RomajiStyle, RubySegment};

use crate::ja_annotator::kana::{
    contains_kanji, is_kanji_char, kana_to_romaji, katakana_to_hiragana,
};

/// Splits a tokenized `surface` and its full Hiragana `reading_hiragana` into aligned
/// [`RubySegment`]s so Furigana sits strictly above Kanji without covering okurigana.
///
/// Examples:
/// - `("食べる", "たべる")` -> `[("食", Some("た")), ("べる", None)]`
/// - `("飛び出す", "とびだす")` -> `[("飛", Some("と")), ("び", None), ("出", Some("だ")), ("す", None)]`
/// - `("お見舞い", "おみまい")` -> `[("お", None), ("見舞", Some("みま")), ("い", None)]`
pub fn align_kanji_ruby(
    surface: &str,
    reading_hiragana: &str,
    style: RomajiStyle,
) -> Vec<RubySegment> {
    if surface.is_empty() {
        return Vec::new();
    }

    let reading = katakana_to_hiragana(reading_hiragana);

    if !contains_kanji(surface) {
        let romaji_source = if reading.is_empty() {
            surface
        } else {
            &reading
        };
        return vec![RubySegment {
            surface: surface.to_string(),
            furigana: None,
            romaji: kana_to_romaji(romaji_source, style),
            is_kanji: false,
        }];
    }

    if reading.is_empty() {
        return vec![RubySegment {
            surface: surface.to_string(),
            furigana: None,
            romaji: surface.to_string(),
            is_kanji: true,
        }];
    }

    let s_chars: Vec<char> = surface.chars().collect();
    let s_hira_chars: Vec<char> = katakana_to_hiragana(surface).chars().collect();
    let r_chars: Vec<char> = reading.chars().collect();

    // 1. Strip matching leading non-Kanji prefix (e.g. polite prefix `お` in `お見舞い`).
    let mut prefix_len = 0usize;
    while prefix_len < s_chars.len()
        && prefix_len < r_chars.len()
        && !is_kanji_char(s_chars[prefix_len])
        && s_hira_chars[prefix_len] == r_chars[prefix_len]
    {
        prefix_len += 1;
    }

    // 2. Strip matching trailing okurigana suffix (e.g. `べる` in `食べる`).
    let mut suffix_len = 0usize;
    while prefix_len + suffix_len < s_chars.len() && prefix_len + suffix_len < r_chars.len() {
        let s_idx = s_chars.len() - 1 - suffix_len;
        let r_idx = r_chars.len() - 1 - suffix_len;
        if !is_kanji_char(s_chars[s_idx]) && s_hira_chars[s_idx] == r_chars[r_idx] {
            suffix_len += 1;
        } else {
            break;
        }
    }

    let mut segments: Vec<RubySegment> = Vec::new();

    if prefix_len > 0 {
        let surf: String = s_chars[..prefix_len].iter().collect();
        let read: String = r_chars[..prefix_len].iter().collect();
        segments.push(RubySegment {
            surface: surf,
            furigana: None,
            romaji: kana_to_romaji(&read, style),
            is_kanji: false,
        });
    }

    let mid_s = &s_chars[prefix_len..s_chars.len() - suffix_len];
    let mid_s_hira = &s_hira_chars[prefix_len..s_hira_chars.len() - suffix_len];
    let mid_r = &r_chars[prefix_len..r_chars.len() - suffix_len];

    if !mid_s.is_empty() {
        align_interior(mid_s, mid_s_hira, mid_r, style, &mut segments);
    }

    if suffix_len > 0 {
        let surf: String = s_chars[s_chars.len() - suffix_len..].iter().collect();
        let read: String = r_chars[r_chars.len() - suffix_len..].iter().collect();
        segments.push(RubySegment {
            surface: surf,
            furigana: None,
            romaji: kana_to_romaji(&read, style),
            is_kanji: false,
        });
    }

    segments
}

/// Aligns an interior slice bounded on both ends by Kanji (e.g. `飛び出` with `とびだ`),
/// splitting on internal Kana anchors when a clean unambiguous match exists.
fn align_interior(
    s_chars: &[char],
    s_hira: &[char],
    r_chars: &[char],
    style: RomajiStyle,
    out: &mut Vec<RubySegment>,
) {
    // Partition `s_chars` into alternating runs of (is_kanji, start..end).
    let mut runs: Vec<(bool, usize, usize)> = Vec::new();
    let mut start = 0usize;
    while start < s_chars.len() {
        let kanji = is_kanji_char(s_chars[start]);
        let mut end = start + 1;
        while end < s_chars.len() && is_kanji_char(s_chars[end]) == kanji {
            end += 1;
        }
        runs.push((kanji, start, end));
        start = end;
    }

    if runs.len() == 1 {
        let surf: String = s_chars.iter().collect();
        let read: String = r_chars.iter().collect();
        let is_kanji = runs[0].0;
        out.push(RubySegment {
            surface: surf,
            furigana: if is_kanji && !read.is_empty() {
                Some(read.clone())
            } else {
                None
            },
            romaji: kana_to_romaji(&read, style),
            is_kanji,
        });
        return;
    }

    // Try matching each non-Kanji anchor sequentially inside `r_chars`.
    let mut matched_ranges: Vec<(bool, usize, usize, usize, usize)> = Vec::new();
    let mut r_cursor = 0usize;
    let mut failed = false;

    for (run_idx, &(is_kanji, s_start, s_end)) in runs.iter().enumerate() {
        if !is_kanji {
            let needle = &s_hira[s_start..s_end];
            // Kanji preceding this anchor must consume at least 1 reading char.
            let search_from = if run_idx > 0 { r_cursor + 1 } else { r_cursor };
            if let Some(rel_pos) = find_subslice(r_chars, search_from, needle) {
                let anchor_r_start = search_from + rel_pos;
                let anchor_r_end = anchor_r_start + needle.len();
                // Close preceding Kanji run if present.
                if let Some(prev) = matched_ranges.last_mut() {
                    if prev.0 {
                        prev.4 = anchor_r_start;
                    }
                }
                matched_ranges.push((false, s_start, s_end, anchor_r_start, anchor_r_end));
                r_cursor = anchor_r_end;
            } else {
                failed = true;
                break;
            }
        } else {
            matched_ranges.push((true, s_start, s_end, r_cursor, r_chars.len()));
        }
    }

    if failed || matched_ranges.iter().any(|r| r.0 && r.3 >= r.4) {
        // Safe fallback: treat the whole interior as a single Kanji span (preserves invariant).
        let surf: String = s_chars.iter().collect();
        let read: String = r_chars.iter().collect();
        out.push(RubySegment {
            surface: surf,
            furigana: if read.is_empty() {
                None
            } else {
                Some(read.clone())
            },
            romaji: kana_to_romaji(&read, style),
            is_kanji: true,
        });
        return;
    }

    for (is_kanji, s_start, s_end, r_start, r_end) in matched_ranges {
        let surf: String = s_chars[s_start..s_end].iter().collect();
        let read: String = r_chars[r_start..r_end].iter().collect();
        out.push(RubySegment {
            surface: surf,
            furigana: if is_kanji && !read.is_empty() {
                Some(read.clone())
            } else {
                None
            },
            romaji: kana_to_romaji(&read, style),
            is_kanji,
        });
    }
}

fn find_subslice(haystack: &[char], from: usize, needle: &[char]) -> Option<usize> {
    if needle.is_empty() || from + needle.len() > haystack.len() {
        return None;
    }
    haystack[from..]
        .windows(needle.len())
        .position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_okurigana_and_mixed_kanji_kana_compounds() {
        let segs = align_kanji_ruby("食べられない", "たべられない", RomajiStyle::Hepburn);
        assert_eq!(segs.len(), 2);
        assert_eq!(segs[0].surface, "食");
        assert_eq!(segs[0].furigana.as_deref(), Some("た"));
        assert!(segs[0].is_kanji);
        assert_eq!(segs[1].surface, "べられない");
        assert_eq!(segs[1].furigana, None);
        assert!(!segs[1].is_kanji);

        let mixed = align_kanji_ruby("飛び出す", "とびだす", RomajiStyle::Hepburn);
        assert_eq!(mixed.len(), 4);
        assert_eq!(mixed[0].surface, "飛");
        assert_eq!(mixed[0].furigana.as_deref(), Some("と"));
        assert_eq!(mixed[1].surface, "び");
        assert_eq!(mixed[1].furigana, None);
        assert_eq!(mixed[2].surface, "出");
        assert_eq!(mixed[2].furigana.as_deref(), Some("だ"));
        assert_eq!(mixed[3].surface, "す");
        assert_eq!(mixed[3].furigana, None);

        let prefixed = align_kanji_ruby("お見舞い", "おみまい", RomajiStyle::Hepburn);
        assert_eq!(prefixed.len(), 3);
        assert_eq!(prefixed[0].surface, "お");
        assert_eq!(prefixed[1].surface, "見舞");
        assert_eq!(prefixed[1].furigana.as_deref(), Some("みま"));
        assert_eq!(prefixed[2].surface, "い");
    }
}
