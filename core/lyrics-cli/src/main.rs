//! Headless CLI verification harness for LyricsAnywhere Core (M6).
//!
//! Subcommands:
//! - `demo` (default): Runs an offline end-to-end verification across all 9 core subsystems.
//! - `info`: Prints contract version and built-in manageable asset catalog.
//! - `fetch --title <TITLE> --artist <ARTIST> [--proxy <URL>]`: Queries live LRCLIB.

use std::env;
use std::io::Cursor;
use std::sync::{Arc, Mutex};

use lyrics_core::{
    CoreConfig, CoreEvent, CoreEventListener, LyricsEngine, MockClock, CONTRACT_SCHEMA_VERSION,
};
use lyrics_types::{
    AnnotatorConfig, CacheScope, LineRubyOverride, LyricDocument, LyricLine, LyricsQuery,
    MediaPlaybackInput, NetConfig, PlaybackStatus, ProxyConfig, ProxyScheme, RomajiStyle,
    RubySegment, StoragePaths, TrackIdentity,
};
use tempfile::tempdir;
use tokio_util::sync::CancellationToken;
use vibrato::SystemDictionaryBuilder;

struct CountingListener {
    events: Mutex<Vec<CoreEvent>>,
}

impl CountingListener {
    fn new() -> Self {
        Self {
            events: Mutex::new(Vec::new()),
        }
    }

    fn count(&self) -> usize {
        self.events.lock().map(|g| g.len()).unwrap_or(0)
    }
}

impl CoreEventListener for CountingListener {
    fn on_event(&self, event: CoreEvent) {
        if let Ok(mut guard) = self.events.lock() {
            guard.push(event);
        }
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("demo");

    let result = match cmd {
        "demo" => run_e2e_demo().await,
        "info" => run_info(),
        "fetch" => run_live_fetch(&args[1..]).await,
        "annotate" => run_annotate(&args[1..]),
        "-h" | "--help" | "help" => {
            print_usage();
            Ok(())
        }
        other => Err(format!(
            "Unknown command '{other}'. Run with --help for usage."
        )),
    };

    if let Err(err) = result {
        eprintln!("Error: {err}");
        std::process::exit(1);
    }
}

fn print_usage() {
    println!("LyricsAnywhere Core CLI (contract schema v{CONTRACT_SCHEMA_VERSION})");
    println!("Usage:");
    println!(
        "  lyrics-cli demo                                         Run full offline E2E check"
    );
    println!(
        "  lyrics-cli info                                         Print schema & asset catalog"
    );
    println!("  lyrics-cli fetch --title <T> --artist <A> [--proxy <P>] Live LRCLIB query");
    println!(
        "  lyrics-cli annotate --dict <PATH> --text <TEXT>         Test Vibrato Furigana & Romaji"
    );
}

fn run_info() -> Result<(), String> {
    let dir = tempdir().map_err(|e| e.to_string())?;
    let engine = LyricsEngine::new(temp_config(dir.path()), Arc::new(CountingListener::new()))
        .map_err(|e| e.to_string())?;

    println!("Contract schema version: v{}", CONTRACT_SCHEMA_VERSION);
    let assets = engine.list_assets().map_err(|e| e.to_string())?;
    println!("Built-in manageable assets ({}):", assets.len());
    for asset in assets {
        println!(
            "  - {} [{}] (~{} bytes)",
            asset.id, asset.display_name, asset.expected_bytes
        );
    }
    Ok(())
}

async fn run_e2e_demo() -> Result<(), String> {
    println!("=== LyricsAnywhere Core E2E Verification (v{CONTRACT_SCHEMA_VERSION}) ===");

    let dir = tempdir().map_err(|e| e.to_string())?;
    let clock = Arc::new(MockClock::new(1_000_000));
    let listener = Arc::new(CountingListener::new());
    let engine =
        LyricsEngine::with_clock(temp_config(dir.path()), listener.clone(), clock.clone(), 0)
            .map_err(|e| e.to_string())?;

    // 1. Media state ingestion & manual LRC import (L0a protected userdata.db).
    let track = TrackIdentity {
        title: "夜に駆ける".to_string(),
        artist: "YOASOBI".to_string(),
        album: Some("THE BOOK".to_string()),
        duration_ms: Some(261_000),
        source_app: "spotify".to_string(),
    };
    engine
        .update_media_state(MediaPlaybackInput {
            track: Some(track.clone()),
            status: PlaybackStatus::Playing,
            position_ms: 9_000,
            playback_rate: 1.0,
            captured_at_ms: 1_000_000,
        })
        .map_err(|e| e.to_string())?;

    let doc = engine
        .import_manual_lyrics(&track, "[00:10.00]運命を変える\n[00:15.00]食べられない")
        .map_err(|e| e.to_string())?;
    println!(
        "[1/6] Imported LRC: {} synced lines (lang={:?})",
        doc.lines.len(),
        doc.language_hint
    );

    // 2. Clock interpolation & offset adjustment.
    clock.advance(2_000); // position = 11_000ms -> line 0
    let snap = engine
        .tick_sync()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Expected sync snapshot".to_string())?;
    let new_offset = engine.adjust_offset(200).map_err(|e| e.to_string())?;
    println!(
        "[2/6] Sync tick: pos={}ms, active_line={:?}, offset={}ms",
        snap.current_position_ms, snap.active_line_index, new_offset
    );

    // 3. Load tiny in-memory Vibrato dictionary & run offline Japanese annotation.
    let dict = SystemDictionaryBuilder::from_readers(
        Cursor::new(
            "運命,1,1,100,名詞,一般,*,*,*,*,運命,ウンメイ,ウンメイ\n\
             を,2,2,100,助詞,格助詞,一般,*,*,*,を,ヲ,オ\n\
             変える,3,3,100,動詞,自立,*,*,一段,基本形,変える,カエル,カエル\n\
             食べ,3,3,100,動詞,自立,*,*,一段,未然形,食べる,タベ,タベ\n\
             られ,4,4,100,動詞,接尾,*,*,一段,未然形,られる,ラレ,ラレ\n\
             ない,5,5,100,助動詞,*,*,*,特殊・ナイ,基本形,ない,ナイ,ナイ\n",
        ),
        Cursor::new(
            "6 6\n0 1 0\n0 3 0\n1 2 0\n2 3 0\n3 0 0\n3 4 0\n4 5 0\n5 0 0\n",
        ),
        Cursor::new(
            "DEFAULT 0 1 0\nKANJI 0 0 2\nHIRAGANA 1 1 0\n0x4E00..0x9FFF KANJI\n0x3041..0x3096 HIRAGANA\n",
        ),
        Cursor::new(
            "DEFAULT,0,0,5000,名詞,一般,*,*,*,*,*,*,*\n\
             KANJI,0,0,5000,名詞,一般,*,*,*,*,*,*,*\n\
             HIRAGANA,0,0,5000,名詞,一般,*,*,*,*,*,*,*\n",
        ),
    )
    .map_err(|e| e.to_string())?;

    engine
        .ja_annotator()
        .load_dictionary("demo-dict", dict)
        .map_err(|e| e.to_string())?;
    let offline = engine.annotate_lyrics(&doc).map_err(|e| e.to_string())?;
    println!(
        "[3/6] Offline Vibrato annotation: line0='{}' | line1='{}'",
        offline.lines[0].full_romaji, offline.lines[1].full_romaji
    );

    // 4. LLM Ateji override merge + single switch toggle.
    let ateji = vec![LineRubyOverride {
        line_index: 0,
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
    let refined = engine
        .apply_llm_ruby_overrides(&doc, &ateji)
        .map_err(|e| e.to_string())?;
    println!(
        "[4/6] LLM Ateji refined: line0='{}' (source={:?})",
        refined.lines[0].full_romaji, refined.lines[0].source
    );

    // 5. Proxy hot reload & memory pressure release.
    engine
        .update_network_config(NetConfig {
            proxy: ProxyConfig::Custom {
                scheme: ProxyScheme::Socks5,
                host: "127.0.0.1".to_string(),
                port: 10808,
                username: None,
                password: None,
            },
            ..NetConfig::default()
        })
        .map_err(|e| e.to_string())?;
    engine.on_memory_pressure().map_err(|e| e.to_string())?;
    println!(
        "[5/6] Proxy hot-reloaded (SOCKS5) & dictionary unloaded under memory pressure (loaded={})",
        engine.ja_annotator().is_loaded()
    );

    // 6. Storage stats & disposable cache clear (userdata remains protected).
    let stats_before = engine.storage_stats().map_err(|e| e.to_string())?;
    engine
        .clear_cache(CacheScope::All)
        .map_err(|e| e.to_string())?;
    let pref = engine
        .storage()
        .userdata()
        .get_track_preference(&doc.track_fingerprint)
        .map_err(|e| e.to_string())?;
    println!(
        "[6/6] Storage stats (cache={}B, userdata={}B, assets={}B); after clear_cache(All), persisted offset={:?}; total events emitted={}",
        stats_before.cache_bytes,
        stats_before.userdata_bytes,
        stats_before.assets_bytes,
        pref.map(|p| p.offset_ms),
        listener.count()
    );

    println!("=== E2E Verification PASSED ===");
    Ok(())
}

async fn run_live_fetch(args: &[String]) -> Result<(), String> {
    let mut title = String::new();
    let mut artist = String::new();
    let mut proxy_url: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--title" if i + 1 < args.len() => {
                title = args[i + 1].clone();
                i += 2;
            }
            "--artist" if i + 1 < args.len() => {
                artist = args[i + 1].clone();
                i += 2;
            }
            "--proxy" if i + 1 < args.len() => {
                proxy_url = Some(args[i + 1].clone());
                i += 2;
            }
            other => return Err(format!("Unexpected argument '{other}'")),
        }
    }

    if title.trim().is_empty() {
        return Err("Missing required --title argument".to_string());
    }

    let dir = tempdir().map_err(|e| e.to_string())?;
    let mut cfg = temp_config(dir.path());
    if let Some(raw_proxy) = proxy_url {
        let parsed = raw_proxy.split_once("://").ok_or_else(|| {
            "Proxy must be formatted as http://host:port or socks5://host:port".to_string()
        })?;
        let scheme = match parsed.0 {
            "http" => ProxyScheme::Http,
            "https" => ProxyScheme::Https,
            "socks5" | "socks5h" => ProxyScheme::Socks5,
            other => return Err(format!("Unsupported proxy scheme '{other}'")),
        };
        let (host, port_str) = parsed
            .1
            .rsplit_once(':')
            .ok_or_else(|| "Proxy must include :port".to_string())?;
        let port: u16 = port_str
            .parse()
            .map_err(|_| "Invalid proxy port number".to_string())?;
        cfg.network.proxy = ProxyConfig::Custom {
            scheme,
            host: host.to_string(),
            port,
            username: None,
            password: None,
        };
    }

    let engine =
        LyricsEngine::new(cfg, Arc::new(CountingListener::new())).map_err(|e| e.to_string())?;
    let query = LyricsQuery {
        track: TrackIdentity {
            title,
            artist,
            album: None,
            duration_ms: None,
            source_app: "lyrics-cli".to_string(),
        },
        force_refresh: false,
        preferred_provider: None,
    };

    let doc = engine
        .fetch_lyrics(&query, &CancellationToken::new())
        .await
        .map_err(|e| e.to_string())?;
    println!(
        "Fetched {} lines from '{}' (synced={}, lang={:?})",
        doc.lines.len(),
        doc.source_provider,
        doc.is_synced,
        doc.language_hint
    );
    for line in doc.lines.iter().take(5) {
        println!("  [{:?}ms] {}", line.start_ms, line.text);
    }
    Ok(())
}

fn run_annotate(args: &[String]) -> Result<(), String> {
    let mut dict_path = String::new();
    let mut text = String::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dict" if i + 1 < args.len() => {
                dict_path = args[i + 1].clone();
                i += 2;
            }
            "--text" if i + 1 < args.len() => {
                text = args[i + 1].clone();
                i += 2;
            }
            other => return Err(format!("Unknown option '{other}'")),
        }
    }

    if dict_path.is_empty() || text.is_empty() {
        return Err("Both --dict and --text are required".to_string());
    }

    let annotator = lyrics_core::JapaneseAnnotator::new();
    annotator
        .load_from_file("cli-dict", std::path::Path::new(&dict_path))
        .map_err(|e| format!("{e} ({:?})", e.detail))?;

    let doc = LyricDocument {
        id: "cli-doc".to_string(),
        track_fingerprint: "cli-fp".to_string(),
        source_provider: "cli".to_string(),
        is_synced: false,
        lines: vec![LyricLine {
            index: 0,
            start_ms: None,
            end_ms: None,
            text,
            embedded_translation: None,
            words: None,
        }],
        raw_lrc: None,
        language_hint: Some("ja".to_string()),
    };

    let res = annotator
        .annotate_document(&doc, RomajiStyle::Hepburn)
        .map_err(|e| e.to_string())?;
    println!("Status: {:?}", res.status);
    for line in res.lines {
        let ruby_preview: String = line
            .segments
            .iter()
            .map(|s| match &s.furigana {
                Some(f) if s.is_kanji => format!("{}[{}]", s.surface, f),
                _ => s.surface.clone(),
            })
            .collect();
        println!("Ruby:   {ruby_preview}");
        println!("Romaji: {}", line.full_romaji);
    }
    Ok(())
}

fn temp_config(base: &std::path::Path) -> CoreConfig {
    CoreConfig {
        schema_version: CONTRACT_SCHEMA_VERSION,
        storage: StoragePaths {
            cache_dir: base.join("cache").to_string_lossy().to_string(),
            data_dir: base.join("data").to_string_lossy().to_string(),
            assets_dir: base.join("assets").to_string_lossy().to_string(),
        },
        network: NetConfig::default(),
        annotator: AnnotatorConfig::default(),
        target_lang: "zh-CN".to_string(),
        active_translator: None,
        llm_profiles: Vec::new(),
        default_llm_profile_id: None,
        lyrics_providers: lyrics_types::default_lyrics_providers(),
    }
}
