//! Three-tier annotation priority merger (`UserEdited > LlmRefined > Offline`)
//! with strict surface conservation checks against LLM hallucinations.

use std::collections::HashMap;

use lyrics_types::{
    AnnotatedLine, AnnotationResult, AnnotationSource, AnnotationStatus, LineRubyOverride,
    LyricLine, RomajiStyle, RubySegment, UserAnnotationOverride,
};

use crate::ja_annotator::kana::{contains_kanji, kana_to_romaji, katakana_to_hiragana};

/// Merges LLM-supplied Ateji (`LineRubyOverride`) patches onto a baseline [`AnnotationResult`].
///
/// Safety guarantees:
/// 1. Priority hierarchy: `UserEdited > LlmRefined > Offline` (lines marked `UserEdited`
///    are never overwritten).
/// 2. Strict surface conservation: concatenating `override.segments[].surface` MUST equal
///    the exact original `LyricLine.text`; otherwise the patch is discarded as a hallucination
///    and the baseline line is preserved intact.
/// 3. Uniform Romaji recomputation: every accepted override has its segment `romaji` and
///    line `full_romaji` recomputed using `style` so Romanization stays consistent song-wide.
pub fn merge_llm_overrides(
    base: &AnnotationResult,
    original_lines: &[LyricLine],
    overrides: &[LineRubyOverride],
    style: RomajiStyle,
) -> AnnotationResult {
    if overrides.is_empty() {
        return base.clone();
    }

    let orig_by_idx: HashMap<u32, &str> = original_lines
        .iter()
        .map(|l| (l.index, l.text.as_str()))
        .collect();

    let override_by_idx: HashMap<u32, &LineRubyOverride> =
        overrides.iter().map(|o| (o.line_index, o)).collect();

    let mut merged_lines = Vec::with_capacity(base.lines.len());

    for line in &base.lines {
        if line.source == AnnotationSource::UserEdited {
            merged_lines.push(line.clone());
            continue;
        }

        let Some(patch) = override_by_idx.get(&line.line_index) else {
            merged_lines.push(line.clone());
            continue;
        };

        let Some(&expected_text) = orig_by_idx.get(&line.line_index) else {
            merged_lines.push(line.clone());
            continue;
        };

        if let Some(refined_line) = validate_and_build_override(patch, expected_text, style) {
            merged_lines.push(refined_line);
        } else {
            // Discard hallucinated or malformed override; fall back safely to baseline.
            merged_lines.push(line.clone());
        }
    }

    AnnotationResult {
        lyric_doc_id: base.lyric_doc_id.clone(),
        status: if !merged_lines.is_empty() {
            AnnotationStatus::Ready
        } else {
            base.status
        },
        lines: merged_lines,
    }
}

/// Applies top-priority user-authored Furigana/Romaji corrections (`AnnotationSource::UserEdited`)
/// onto a baseline [`AnnotationResult`].
///
/// Works even when the baseline is degraded (`DictionaryNotReady` / `NotApplicable`) so users
/// can still manually annotate specific lines without waiting for an offline dictionary.
pub fn merge_user_overrides(
    base: &AnnotationResult,
    original_lines: &[LyricLine],
    overrides: &[UserAnnotationOverride],
    style: RomajiStyle,
) -> AnnotationResult {
    if overrides.is_empty() {
        return base.clone();
    }

    let orig_by_idx: HashMap<u32, &str> = original_lines
        .iter()
        .map(|l| (l.index, l.text.as_str()))
        .collect();

    let override_by_idx: HashMap<u32, &UserAnnotationOverride> =
        overrides.iter().map(|o| (o.line_index, o)).collect();

    let mut base_by_idx: HashMap<u32, AnnotatedLine> = base
        .lines
        .iter()
        .cloned()
        .map(|l| (l.line_index, l))
        .collect();

    let mut applied_any = false;
    for (line_idx, ov) in override_by_idx {
        let Some(&expected_text) = orig_by_idx.get(&line_idx) else {
            continue;
        };
        if let Some(edited) = build_user_edited_line(ov, expected_text, style) {
            base_by_idx.insert(line_idx, edited);
            applied_any = true;
        }
    }

    if !applied_any {
        return base.clone();
    }

    let mut merged_lines: Vec<AnnotatedLine> = base_by_idx.into_values().collect();
    merged_lines.sort_by_key(|l| l.line_index);

    AnnotationResult {
        lyric_doc_id: base.lyric_doc_id.clone(),
        status: AnnotationStatus::Ready,
        lines: merged_lines,
    }
}

/// Validates and normalizes a [`UserAnnotationOverride`] against `expected_text`.
pub fn build_user_edited_line(
    patch: &UserAnnotationOverride,
    expected_text: &str,
    style: RomajiStyle,
) -> Option<AnnotatedLine> {
    if patch.segments.is_empty() {
        return None;
    }

    let reconstructed: String = patch.segments.iter().map(|s| s.surface.as_str()).collect();
    if reconstructed != expected_text {
        return None;
    }

    let mut normalized_segments = Vec::with_capacity(patch.segments.len());
    for seg in &patch.segments {
        let is_kanji = seg.is_kanji || contains_kanji(&seg.surface);
        let furigana = seg
            .furigana
            .as_deref()
            .map(str::trim)
            .filter(|f| !f.is_empty())
            .map(katakana_to_hiragana);
        let reading_for_romaji = furigana.as_deref().unwrap_or(seg.surface.as_str());
        let romaji = kana_to_romaji(reading_for_romaji, style);

        normalized_segments.push(RubySegment {
            surface: seg.surface.clone(),
            furigana,
            romaji,
            is_kanji,
        });
    }

    let full_romaji = patch
        .full_romaji
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| {
            join_romaji_tokens(normalized_segments.iter().map(|s| s.romaji.as_str()))
        });

    Some(AnnotatedLine {
        line_index: patch.line_index,
        segments: normalized_segments,
        full_romaji,
        source: AnnotationSource::UserEdited,
    })
}

fn validate_and_build_override(
    patch: &LineRubyOverride,
    expected_text: &str,
    style: RomajiStyle,
) -> Option<AnnotatedLine> {
    if patch.segments.is_empty() {
        return None;
    }

    // Strict surface conservation check: LLM must not alter, drop, or insert characters.
    let reconstructed: String = patch.segments.iter().map(|s| s.surface.as_str()).collect();
    if reconstructed != expected_text {
        return None;
    }

    let mut normalized_segments = Vec::with_capacity(patch.segments.len());
    for seg in &patch.segments {
        let is_kanji = seg.is_kanji || contains_kanji(&seg.surface);
        let furigana = seg
            .furigana
            .as_deref()
            .map(str::trim)
            .filter(|f| !f.is_empty())
            .map(katakana_to_hiragana);

        // Always recompute Romaji from Furigana (or surface kana) using the active RomajiStyle.
        let reading_for_romaji = furigana.as_deref().unwrap_or(seg.surface.as_str());
        let romaji = kana_to_romaji(reading_for_romaji, style);

        normalized_segments.push(RubySegment {
            surface: seg.surface.clone(),
            furigana: if is_kanji { furigana } else { None },
            romaji,
            is_kanji,
        });
    }

    let full_romaji = join_romaji_tokens(normalized_segments.iter().map(|s| s.romaji.as_str()));

    Some(AnnotatedLine {
        line_index: patch.line_index,
        segments: normalized_segments,
        full_romaji,
        source: AnnotationSource::LlmRefined,
    })
}

/// Joins token/segment Romaji strings into a clean, readable line without awkward spaces
/// before punctuation or inside whitespace runs.
pub fn join_romaji_tokens<'a>(tokens: impl IntoIterator<Item = &'a str>) -> String {
    let mut out = String::new();
    for raw in tokens {
        let tok = raw.trim();
        if tok.is_empty() {
            continue;
        }
        let is_closing_punct = tok.chars().all(|c| {
            matches!(
                c,
                ',' | '.' | '!' | '?' | '、' | '。' | '！' | '？' | ')' | '）' | '」' | '』'
            )
        });

        if !out.is_empty() && !is_closing_punct && !out.ends_with('(') && !out.ends_with('「') {
            out.push(' ');
        }
        out.push_str(tok);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_line(index: u32, text: &str) -> LyricLine {
        LyricLine {
            index,
            start_ms: Some(u64::from(index) * 5_000),
            end_ms: None,
            text: text.to_string(),
            embedded_translation: None,
            words: None,
        }
    }

    #[test]
    fn applies_valid_ateji_override_and_rejects_hallucination_or_user_edited_overwrite() {
        let original = vec![
            sample_line(0, "運命の夜"),
            sample_line(1, "地球を回る"),
            sample_line(2, "私だけの歌"),
        ];

        let base = AnnotationResult {
            lyric_doc_id: "doc-1".to_string(),
            status: AnnotationStatus::Ready,
            lines: vec![
                AnnotatedLine {
                    line_index: 0,
                    segments: vec![
                        RubySegment {
                            surface: "運命".to_string(),
                            furigana: Some("うんめい".to_string()),
                            romaji: "unmei".to_string(),
                            is_kanji: true,
                        },
                        RubySegment {
                            surface: "の".to_string(),
                            furigana: None,
                            romaji: "no".to_string(),
                            is_kanji: false,
                        },
                        RubySegment {
                            surface: "夜".to_string(),
                            furigana: Some("よる".to_string()),
                            romaji: "yoru".to_string(),
                            is_kanji: true,
                        },
                    ],
                    full_romaji: "unmei no yoru".to_string(),
                    source: AnnotationSource::Offline,
                },
                AnnotatedLine {
                    line_index: 1,
                    segments: vec![RubySegment {
                        surface: "地球を回る".to_string(),
                        furigana: Some("ちきゅうをまわる".to_string()),
                        romaji: "chikyuu o mawaru".to_string(),
                        is_kanji: true,
                    }],
                    full_romaji: "chikyuu o mawaru".to_string(),
                    source: AnnotationSource::Offline,
                },
                AnnotatedLine {
                    line_index: 2,
                    segments: vec![RubySegment {
                        surface: "私だけの歌".to_string(),
                        furigana: Some("あたしだけのうた".to_string()),
                        romaji: "atashi dake no uta".to_string(),
                        is_kanji: true,
                    }],
                    full_romaji: "atashi dake no uta".to_string(),
                    source: AnnotationSource::UserEdited,
                },
            ],
        };

        let overrides = vec![
            // Line 0: Valid Ateji override (`運命` sung as `さだめ` instead of `うんめい`).
            LineRubyOverride {
                line_index: 0,
                segments: vec![
                    RubySegment {
                        surface: "運命".to_string(),
                        furigana: Some("サダメ".to_string()), // Katakana normalized to Hiragana!
                        romaji: "ignored-by-core".to_string(),
                        is_kanji: true,
                    },
                    RubySegment {
                        surface: "の".to_string(),
                        furigana: None,
                        romaji: String::new(),
                        is_kanji: false,
                    },
                    RubySegment {
                        surface: "夜".to_string(),
                        furigana: Some("よる".to_string()),
                        romaji: String::new(),
                        is_kanji: true,
                    },
                ],
            },
            // Line 1: Hallucinated surface (LLM changed `地球` to `星`!) -> MUST BE REJECTED!
            LineRubyOverride {
                line_index: 1,
                segments: vec![RubySegment {
                    surface: "星を回る".to_string(),
                    furigana: Some("ほしをまわる".to_string()),
                    romaji: String::new(),
                    is_kanji: true,
                }],
            },
            // Line 2: UserEdited line -> MUST NEVER BE OVERWRITTEN!
            LineRubyOverride {
                line_index: 2,
                segments: vec![RubySegment {
                    surface: "私だけの歌".to_string(),
                    furigana: Some("わたしだけのうた".to_string()),
                    romaji: String::new(),
                    is_kanji: true,
                }],
            },
        ];

        let merged = merge_llm_overrides(&base, &original, &overrides, RomajiStyle::Hepburn);

        // Line 0: refined to sadame, normalized Hiragana + recomputed Romaji.
        assert_eq!(merged.lines[0].source, AnnotationSource::LlmRefined);
        assert_eq!(
            merged.lines[0].segments[0].furigana.as_deref(),
            Some("さだめ")
        );
        assert_eq!(merged.lines[0].segments[0].romaji, "sadame");
        assert_eq!(merged.lines[0].full_romaji, "sadame no yoru");

        // Line 1: hallucinated override rejected -> Offline baseline intact!
        assert_eq!(merged.lines[1].source, AnnotationSource::Offline);
        assert_eq!(merged.lines[1].segments[0].surface, "地球を回る");

        // Line 2: UserEdited protected!
        assert_eq!(merged.lines[2].source, AnnotationSource::UserEdited);
        assert_eq!(merged.lines[2].full_romaji, "atashi dake no uta");
    }
}
