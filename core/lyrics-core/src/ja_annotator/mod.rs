//! Japanese morphological analysis (Furigana / Ruby alignment & Romaji) powered by Vibrato (M4).
//!
//! Supports hot dictionary loading/unloading (auto-detecting Zstandard `.dic.zst` vs raw `.dic`),
//! graceful degradation when no dictionary is loaded, particle pronunciation handling (`は/へ/を`),
//! and three-tier priority merging (`UserEdited > LlmRefined > Offline`) with surface conservation.

pub mod kana;
pub mod merger;
pub mod ruby;

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::RwLock;

use lyrics_types::{
    AnnotatedLine, AnnotationResult, AnnotationSource, AnnotationStatus, CoreError, CoreResult,
    ErrorCode, LineRubyOverride, LyricDocument, LyricLine, RomajiStyle, RubySegment,
};
use ruzstd::StreamingDecoder;
use vibrato::{Dictionary, Tokenizer};

use crate::lyrics::normalizer::contains_japanese_kana;

pub use self::kana::{contains_kanji, kana_to_romaji, katakana_to_hiragana};
pub use self::merger::{
    build_user_edited_line, join_romaji_tokens, merge_llm_overrides, merge_user_overrides,
};
pub use self::ruby::align_kanji_ruby;

/// Cache key namespace for offline Vibrato morphological annotations inside `cache.db`.
pub const OFFLINE_ANNOTATOR_VERSION: &str = "vibrato-offline-v1";
/// Cache key namespace for LLM-refined Ateji overlay annotations inside `cache.db`.
pub const LLM_REFINED_ANNOTATOR_VERSION: &str = "vibrato-llm-refined-v1";

/// Zstandard frame magic number (`0xFD2FB528` little-endian).
const ZSTD_MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];

struct LoadedDictionary {
    asset_id: String,
    tokenizer: Tokenizer,
}

/// Thread-safe Japanese Furigana & Romaji annotator supporting runtime hot load/unload.
pub struct JapaneseAnnotator {
    loaded: RwLock<Option<LoadedDictionary>>,
}

impl JapaneseAnnotator {
    /// Creates an initially unloaded [`JapaneseAnnotator`].
    pub fn new() -> Self {
        Self {
            loaded: RwLock::new(None),
        }
    }

    /// Loads a Vibrato dictionary file from disk (supports `.dic.zst`, uncompressed `.dic`,
    /// and transparently self-heals legacy `.tar.xz` archives previously saved before extraction).
    pub fn load_from_file(&self, asset_id: impl Into<String>, path: &Path) -> CoreResult<()> {
        if crate::assets::is_xz_archive(path) {
            let temp_extracted = path.with_extension("extract.tmp");
            if let Err(err) = crate::assets::extract_dictionary_from_tar_xz(path, &temp_extracted) {
                let _ = std::fs::remove_file(&temp_extracted);
                return Err(err);
            }
            if let Err(err) = crate::assets::atomic_move(&temp_extracted, path) {
                let _ = std::fs::remove_file(&temp_extracted);
                return Err(err);
            }
        }

        let mut file = File::open(path).map_err(|err| {
            CoreError::new(
                ErrorCode::DictionaryNotReady,
                "Failed to open Japanese dictionary file",
            )
            .with_detail(err.to_string())
        })?;

        let mut magic = [0u8; 4];
        let bytes_read = file.read(&mut magic).map_err(|err| {
            CoreError::new(
                ErrorCode::DictionaryNotReady,
                "Failed to inspect Japanese dictionary header",
            )
            .with_detail(err.to_string())
        })?;
        file.seek(SeekFrom::Start(0)).map_err(|err| {
            CoreError::new(
                ErrorCode::DictionaryNotReady,
                "Failed to rewind Japanese dictionary file",
            )
            .with_detail(err.to_string())
        })?;

        let dict = if bytes_read == 4 && magic == ZSTD_MAGIC {
            let buffered = BufReader::new(file);
            let decoder = StreamingDecoder::new(buffered).map_err(|err| {
                CoreError::new(
                    ErrorCode::DictionaryNotReady,
                    "Failed to initialize Zstandard decoder for Japanese dictionary",
                )
                .with_detail(err.to_string())
            })?;
            Dictionary::read(decoder).map_err(|err| {
                CoreError::new(
                    ErrorCode::DictionaryNotReady,
                    "Failed to deserialize compressed Vibrato dictionary",
                )
                .with_detail(err.to_string())
            })?
        } else {
            let buffered = BufReader::new(file);
            Dictionary::read(buffered).map_err(|err| {
                CoreError::new(
                    ErrorCode::DictionaryNotReady,
                    "Failed to deserialize Vibrato dictionary",
                )
                .with_detail(err.to_string())
            })?
        };

        self.load_dictionary(asset_id, dict)
    }

    /// Loads an already-constructed [`vibrato::Dictionary`] into memory.
    pub fn load_dictionary(&self, asset_id: impl Into<String>, dict: Dictionary) -> CoreResult<()> {
        let tokenizer = Tokenizer::new(dict);
        let mut guard = self.loaded.write().map_err(|_| {
            CoreError::new(ErrorCode::InternalError, "Japanese annotator lock poisoned")
        })?;
        *guard = Some(LoadedDictionary {
            asset_id: asset_id.into(),
            tokenizer,
        });
        Ok(())
    }

    /// Drops the currently loaded dictionary from memory, immediately releasing RAM and file handles.
    ///
    /// Returns the `asset_id` that was unloaded, if any.
    pub fn unload(&self) -> CoreResult<Option<String>> {
        let mut guard = self.loaded.write().map_err(|_| {
            CoreError::new(ErrorCode::InternalError, "Japanese annotator lock poisoned")
        })?;
        Ok(guard.take().map(|d| d.asset_id))
    }

    /// Returns `true` if a Japanese dictionary is currently resident in memory.
    pub fn is_loaded(&self) -> bool {
        self.loaded.read().map(|g| g.is_some()).unwrap_or(false)
    }

    /// Returns the asset ID of the currently loaded dictionary, if any.
    pub fn loaded_asset_id(&self) -> Option<String> {
        self.loaded
            .read()
            .ok()
            .and_then(|g| g.as_ref().map(|d| d.asset_id.clone()))
    }

    /// Annotates all lines of `doc` with Furigana & Romaji using the loaded Vibrato dictionary.
    ///
    /// Gracefully returns:
    /// - `AnnotationStatus::NotApplicable` if the song contains no Japanese script.
    /// - `AnnotationStatus::DictionaryNotReady` if no dictionary is currently loaded.
    pub fn annotate_document(
        &self,
        doc: &LyricDocument,
        style: RomajiStyle,
    ) -> CoreResult<AnnotationResult> {
        if !document_needs_japanese_annotation(doc) {
            return Ok(AnnotationResult {
                lyric_doc_id: doc.id.clone(),
                status: AnnotationStatus::NotApplicable,
                lines: Vec::new(),
            });
        }

        let guard = self.loaded.read().map_err(|_| {
            CoreError::new(ErrorCode::InternalError, "Japanese annotator lock poisoned")
        })?;
        let Some(loaded) = guard.as_ref() else {
            return Ok(AnnotationResult {
                lyric_doc_id: doc.id.clone(),
                status: AnnotationStatus::DictionaryNotReady,
                lines: Vec::new(),
            });
        };

        let mut worker = loaded.tokenizer.new_worker();
        let mut annotated_lines = Vec::with_capacity(doc.lines.len());

        for line in &doc.lines {
            let annotated = annotate_single_line(&mut worker, line, style);
            annotated_lines.push(annotated);
        }

        Ok(AnnotationResult {
            lyric_doc_id: doc.id.clone(),
            status: AnnotationStatus::Ready,
            lines: annotated_lines,
        })
    }

    /// Merges LLM Ateji overrides onto an existing baseline [`AnnotationResult`] with strict
    /// conservation checks and uniform Romaji recomputation.
    pub fn apply_llm_overrides(
        base: &AnnotationResult,
        original_lines: &[LyricLine],
        overrides: &[LineRubyOverride],
        style: RomajiStyle,
    ) -> AnnotationResult {
        merge_llm_overrides(base, original_lines, overrides, style)
    }
}

impl Default for JapaneseAnnotator {
    fn default() -> Self {
        Self::new()
    }
}

pub(crate) fn document_needs_japanese_annotation(doc: &LyricDocument) -> bool {
    if doc.language_hint.as_deref() == Some("ja") {
        return true;
    }
    doc.lines
        .iter()
        .any(|line| contains_japanese_kana(&line.text))
}

fn annotate_single_line(
    worker: &mut vibrato::tokenizer::worker::Worker,
    line: &LyricLine,
    style: RomajiStyle,
) -> AnnotatedLine {
    if line.text.trim().is_empty() {
        return AnnotatedLine {
            line_index: line.index,
            segments: Vec::new(),
            full_romaji: String::new(),
            source: AnnotationSource::Offline,
        };
    }

    worker.reset_sentence(&line.text);
    worker.tokenize();

    let mut segments: Vec<RubySegment> = Vec::new();
    let mut token_romajis: Vec<String> = Vec::new();

    for token in worker.token_iter() {
        let surface = token.surface();
        let feature = token.feature();

        // Special-case grammatical particles (`助詞`) whose spoken reading differs (`は/へ/を`).
        if is_particle_feature(feature) {
            if let Some((_spoken_hira, spoken_romaji)) = kana::particle_pronunciation(surface) {
                segments.push(RubySegment {
                    surface: surface.to_string(),
                    furigana: None,
                    romaji: spoken_romaji.to_string(),
                    is_kanji: false,
                });
                token_romajis.push(spoken_romaji.to_string());
                continue;
            }
        }

        let reading_hira = extract_reading_hiragana(surface, feature);
        let aligned = align_kanji_ruby(surface, &reading_hira, style);

        let token_romaji: String = aligned.iter().map(|s| s.romaji.as_str()).collect();
        if !token_romaji.trim().is_empty() {
            token_romajis.push(token_romaji);
        }
        segments.extend(aligned);
    }

    let full_romaji = join_romaji_tokens(token_romajis.iter().map(String::as_str));

    AnnotatedLine {
        line_index: line.index,
        segments,
        full_romaji,
        source: AnnotationSource::Offline,
    }
}

fn is_particle_feature(feature: &str) -> bool {
    feature.split(',').next() == Some("助詞")
}

/// Extracts the Hiragana reading from either IPADIC (9 columns, col 7 = reading) or
/// UniDic (17+/29 columns, col 9 = pron or col 6 = kana) CSV feature strings.
fn extract_reading_hiragana(surface: &str, feature: &str) -> String {
    let cols: Vec<&str> = feature.split(',').collect();

    // UniDic 29-col / 17-col typically stores kana at index 6 and pronunciation at index 9.
    // IPADIC 9-col stores reading at index 7 and pronunciation at index 8.
    let candidate_indices: &[usize] = if cols.len() >= 17 {
        &[6, 9, 7]
    } else if cols.len() >= 9 {
        &[7, 8]
    } else if cols.len() >= 8 {
        &[7]
    } else {
        &[]
    };

    for &idx in candidate_indices {
        if let Some(&val) = cols.get(idx) {
            let trimmed = val.trim();
            if !trimmed.is_empty() && trimmed != "*" && trimmed.chars().all(kana::is_kana_char) {
                return katakana_to_hiragana(trimmed);
            }
        }
    }

    // Fallback when token is unknown or already pure Kana/Latin.
    katakana_to_hiragana(surface)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use vibrato::SystemDictionaryBuilder;

    use crate::lyrics::parse_lyrics;

    use super::*;

    /// Compiles an authentic tiny MeCab/IPADIC-format Vibrato dictionary completely in memory
    /// so unit tests exercise real Viterbi tokenization with zero external file downloads.
    fn build_tiny_test_dictionary() -> Dictionary {
        let lex_csv = "\
食べる,1,1,100,動詞,自立,*,*,一段,基本形,食べる,タベル,タベル
食べ,1,1,100,動詞,自立,*,*,一段,未然形,食べる,タベ,タベ
られ,2,2,100,動詞,接尾,*,*,一段,未然形,られる,ラレ,ラレ
ない,3,3,100,助動詞,*,*,*,特殊・ナイ,基本形,ない,ナイ,ナイ
私,4,4,100,名詞,代名詞,一般,*,*,*,私,ワタシ,ワタシ
は,5,5,100,助詞,係助詞,*,*,*,*,は,ハ,ワ
東京,4,4,100,名詞,固有名詞,地域,一般,*,*,東京,トウキョウ,トーキョー
へ,5,5,100,助詞,格助詞,一般,*,*,*,へ,ヘ,エ
行く,1,1,100,動詞,自立,*,*,五段・カ行促音便,基本形,行く,イク,イク
運命,4,4,100,名詞,一般,*,*,*,*,運命,ウンメイ,ウンメイ
を,5,5,100,助詞,格助詞,一般,*,*,*,を,ヲ,オ
変える,1,1,100,動詞,自立,*,*,一段,基本形,変える,カエル,カエル
";
        let matrix_def = "\
6 6
0 1 0
0 4 0
1 0 0
1 2 0
2 3 0
3 0 0
4 5 0
5 1 0
5 4 0
";
        let char_def = "\
DEFAULT 0 1 0
KANJI 0 0 2
HIRAGANA 1 1 0
0x4E00..0x9FFF KANJI
0x3041..0x3096 HIRAGANA
";
        let unk_def = "\
DEFAULT,0,0,5000,名詞,一般,*,*,*,*,*,*,*
KANJI,0,0,5000,名詞,一般,*,*,*,*,*,*,*
HIRAGANA,0,0,5000,名詞,一般,*,*,*,*,*,*,*
";

        SystemDictionaryBuilder::from_readers(
            Cursor::new(lex_csv),
            Cursor::new(matrix_def),
            Cursor::new(char_def),
            Cursor::new(unk_def),
        )
        .expect("build in-memory Vibrato test dictionary")
    }

    #[test]
    fn degrades_gracefully_when_unloaded_and_annotates_particles_okurigana_and_ateji_when_loaded() {
        let annotator = JapaneseAnnotator::new();
        assert!(!annotator.is_loaded());

        let lrc = "\
[00:01.00]私は東京へ行く
[00:05.00]食べられない
[00:10.00]運命を変える
";
        let doc = parse_lyrics(lrc, "fp-ja", "lrclib").expect("parse ja LRC");

        // Unloaded: returns DictionaryNotReady without failing.
        let degraded = annotator
            .annotate_document(&doc, RomajiStyle::Hepburn)
            .expect("unloaded must degrade gracefully");
        assert_eq!(degraded.status, AnnotationStatus::DictionaryNotReady);
        assert!(degraded.lines.is_empty());

        // Non-Japanese track: returns NotApplicable even when unloaded.
        let en_doc = parse_lyrics("[00:01.00]Hello world", "fp-en", "lrclib").expect("en LRC");
        let en_res = annotator
            .annotate_document(&en_doc, RomajiStyle::Hepburn)
            .expect("en track");
        assert_eq!(en_res.status, AnnotationStatus::NotApplicable);

        // Load real Vibrato dictionary into memory.
        annotator
            .load_dictionary("test-ja-dict", build_tiny_test_dictionary())
            .expect("load dictionary");
        assert!(annotator.is_loaded());
        assert_eq!(annotator.loaded_asset_id().as_deref(), Some("test-ja-dict"));

        let res = annotator
            .annotate_document(&doc, RomajiStyle::Hepburn)
            .expect("annotate document");
        assert_eq!(res.status, AnnotationStatus::Ready);
        assert_eq!(res.lines.len(), 3);

        // Line 0: `私は東京へ行く` -> particles `は` -> `wa`, `へ` -> `e`, `行` gets `い`, `く` stays plain!
        assert_eq!(res.lines[0].full_romaji, "watashi wa toukyou e iku");
        assert_eq!(res.lines[0].segments[0].surface, "私");
        assert_eq!(res.lines[0].segments[0].furigana.as_deref(), Some("わたし"));
        assert_eq!(res.lines[0].segments[1].surface, "は");
        assert_eq!(res.lines[0].segments[1].romaji, "wa");

        // Line 1: `食べられない` -> `食` gets `た`, okurigana `べ` stays unannotated.
        assert_eq!(res.lines[1].full_romaji, "tabe rare nai");
        assert_eq!(res.lines[1].segments[0].surface, "食");
        assert_eq!(res.lines[1].segments[0].furigana.as_deref(), Some("た"));
        assert_eq!(res.lines[1].segments[1].surface, "べ");
        assert_eq!(res.lines[1].segments[1].furigana, None);

        // Line 2: Offline reading is `うんめい` (`unmei o kaeru`).
        assert_eq!(res.lines[2].full_romaji, "unmei o kaeru");

        // Now apply LLM Ateji override (`運命` sung as `さだめ`).
        let ateji = vec![LineRubyOverride {
            line_index: 2,
            segments: vec![
                RubySegment {
                    surface: "運命".to_string(),
                    furigana: Some("さだめ".to_string()),
                    romaji: String::new(),
                    is_kanji: true,
                },
                RubySegment {
                    surface: "を".to_string(),
                    furigana: None,
                    romaji: String::new(),
                    is_kanji: false,
                },
                RubySegment {
                    surface: "変".to_string(),
                    furigana: Some("か".to_string()),
                    romaji: String::new(),
                    is_kanji: true,
                },
                RubySegment {
                    surface: "える".to_string(),
                    furigana: None,
                    romaji: String::new(),
                    is_kanji: false,
                },
            ],
        }];
        let refined =
            JapaneseAnnotator::apply_llm_overrides(&res, &doc.lines, &ateji, RomajiStyle::Hepburn);
        assert_eq!(refined.lines[2].source, AnnotationSource::LlmRefined);
        assert_eq!(refined.lines[2].full_romaji, "sadame o ka eru");

        // Unload frees memory and returns previous asset ID.
        assert_eq!(
            annotator.unload().expect("unload").as_deref(),
            Some("test-ja-dict")
        );
        assert!(!annotator.is_loaded());
    }
}
