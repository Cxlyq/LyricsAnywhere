//! Built-in manageable asset manifest definitions (e.g. Vibrato Japanese dictionaries).

use lyrics_types::AssetKind;

/// Default compact Japanese dictionary asset ID (IPADIC, lightweight ~12 MB compressed).
pub const ASSET_ID_JA_IPADIC: &str = "ja-ipadic-v1";
/// Default comprehensive modern Japanese dictionary asset ID (UniDic CWJ, higher accuracy).
pub const ASSET_ID_JA_UNIDIC: &str = "ja-unidic-cwj-v1";

/// Static catalog entry describing a downloadable manageable asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetManifestEntry {
    /// Stable asset identifier.
    pub id: String,
    /// Asset category.
    pub kind: AssetKind,
    /// Human-readable display name shown in the frontend Asset Manager UI.
    pub display_name: String,
    /// Short summary of size vs. accuracy trade-offs.
    pub description: String,
    /// Semantic or release version string.
    pub version: String,
    /// Filename used when installed under `assets_dir`.
    pub filename: String,
    /// Remote download URL (fetched through `NetClient` with active proxy config).
    pub download_url: String,
    /// Estimated download size in bytes.
    pub expected_bytes: u64,
    /// Expected lowercase hex SHA-256 digest (empty string skips digest enforcement for custom mirrors).
    pub sha256: String,
}

/// Returns the default built-in manifest catalog of Japanese morphological dictionaries.
pub fn default_asset_manifests() -> Vec<AssetManifestEntry> {
    vec![
        AssetManifestEntry {
            id: ASSET_ID_JA_IPADIC.to_string(),
            kind: AssetKind::JapaneseDictionary,
            display_name: "Japanese Dictionary (IPADIC Compact)".to_string(),
            description: "Lightweight MeCab IPADIC dictionary (~8 MB, fast load) for offline Furigana and Romaji on desktop and mobile.".to_string(),
            version: "2.7.0".to_string(),
            filename: "ipadic-mecab-2_7_0.dic.zst".to_string(),
            download_url: "https://github.com/daac-tools/vibrato/releases/download/v0.5.0/ipadic-mecab-2_7_0.tar.xz".to_string(),
            expected_bytes: 7_704_680,
            sha256: String::new(),
        },
        AssetManifestEntry {
            id: ASSET_ID_JA_UNIDIC.to_string(),
            kind: AssetKind::JapaneseDictionary,
            display_name: "Japanese Dictionary (UniDic CWJ)".to_string(),
            description: "Comprehensive modern UniDic dictionary (~402 MB download, high RAM usage) with stronger coverage of contemporary Japanese and colloquial lyrics.".to_string(),
            version: "3.1.1".to_string(),
            filename: "unidic-cwj-3_1_1.dic.zst".to_string(),
            download_url: "https://github.com/daac-tools/vibrato/releases/download/v0.5.0/unidic-cwj-3_1_1.tar.xz".to_string(),
            expected_bytes: 402_476_448,
            sha256: String::new(),
        },
    ]
}
