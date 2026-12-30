/**
 * Canonical English UI message catalog for LyricsAnywhere Desktop.
 *
 * Every other locale file MUST implement `MessageCatalog` so TypeScript enforces
 * 100% key parity across Simplified Chinese (`zh-CN`), Japanese (`ja`), and English (`en`).
 */

export const en = {
  // App & Navigation
  "app.name": "LyricsAnywhere",
  "nav.ariaLabel": "Main navigation",
  "nav.lyrics": "Lyrics & AI Explainer",
  "nav.appearance": "Overlay & Appearance",
  "nav.network": "Proxy & AI Services",
  "nav.assets": "Assets & Storage",

  // Sidebar quick actions
  "sidebar.lockOverlay": "Lock Overlay",
  "sidebar.unlockOverlay": "Unlock Overlay",
  "sidebar.hideOverlay": "Hide Overlay",
  "sidebar.showOverlay": "Show Overlay",
  "sidebar.quit": "Quit LyricsAnywhere",
  "sidebar.quitTitle":
    "Exit LyricsAnywhere completely (closes both Main window and Floating Overlay)",
  "sidebar.mockPlayPause": "Mock Play/Pause",
  "sidebar.mockNextTrack": "Mock Next Track",

  // Common actions & states
  "common.dismiss": "Dismiss",
  "common.cancel": "Cancel",
  "common.retry": "Retry",
  "common.save": "Save",
  "common.search": "Search",
  "common.searching": "Searching...",
  "common.working": "Working...",
  "common.default": "Default",
  "common.synced": "Synced",
  "common.plain": "Plain",
  "common.manual": "Manual",
  "common.edited": "Edited",
  "common.delete": "Delete",

  // Lyrics & Manual Search panel
  "lyrics.noActiveTrack": "No Active Track",
  "lyrics.startPlayingHint":
    "Start playing a track on your system (Spotify, Edge, Apple Music, etc.)",
  "lyrics.offsetEarlier": "-200ms",
  "lyrics.offsetLater": "+200ms",
  "lyrics.offsetMs": "{ms}ms",
  "lyrics.refetch": "Refetch",
  "lyrics.importBtn": "Import LRC",
  "lyrics.revertManualBtn": "Revert",
  "lyrics.revertManualTitle": "Delete imported manual lyrics and revert to automatic lookup",
  "lyrics.manualSearchPlaceholder": "Manual lyrics search keyword...",
  "lyrics.emptyHint":
    "Click any lyric line once loaded to inspect vocabulary and grammar.",
  "lyrics.lineActionsTitle": "Edit or correct this line (right-click)",
  "lyrics.contextMenuLabel": "Lyric line actions",
  "lyrics.ctxEditAll": "Edit & Correct Line...",
  "lyrics.ctxEditText": "Edit Lyric Text",
  "lyrics.ctxEditRuby": "Edit Furigana & Romaji",
  "lyrics.ctxEditTranslation": "Edit Translation",
  "lyrics.ctxResetLine": "Reset Line Corrections",

  // Line Correction modal
  "correctionModal.title": "Edit & Correct Lyric Line",
  "correctionModal.subtitle":
    "Corrections are stored in protected userdata.db with top priority and survive clearing cache.",
  "correctionModal.lineBadge": "Line #{num}",
  "correctionModal.lyricTextLabel": "Lyric Text",
  "correctionModal.lyricTextHint":
    "Changing the lyric text forks this song into Manual Lyrics while keeping all timestamps and other lines' corrections.",
  "correctionModal.rubySectionTitle": "Furigana & Romaji",
  "correctionModal.rubyPreviewLabel": "Live Preview",
  "correctionModal.rubyTextChangedHint":
    "Lyric text changed: leave Furigana blank to re-annotate automatically with Vibrato, or supply a reading below.",
  "correctionModal.rubyNoKanjiHint":
    "No Kanji segments detected on this line. You can still set a custom Romaji override below.",
  "correctionModal.segmentSurface": "Surface",
  "correctionModal.segmentFurigana": "Furigana (Hiragana)",
  "correctionModal.segmentFuriganaPlaceholder": "Hiragana reading...",
  "correctionModal.customRomajiLabel": "Custom Romaji (Optional)",
  "correctionModal.customRomajiPlaceholder":
    "Leave blank to auto-compute from Furigana",
  "correctionModal.translationLabel": "Translation ({lang})",
  "correctionModal.translationPlaceholder":
    "Enter corrected translation (clear to remove custom translation override)",
  "correctionModal.resetBtn": "Reset Line",
  "correctionModal.saveBtn": "Save Correction",
  "correctionModal.savingBtn": "Saving...",

  // Manual Lyrics Import modal
  "importModal.title": "Import Custom Lyrics",
  "importModal.subtitle":
    "Import a local .lrc or plain-text file, or paste lyrics directly. Saved in userdata.db with top priority.",
  "importModal.chooseFile": "Choose .lrc / .txt File",
  "importModal.dropHint": "or drop a .lrc / .txt file here",
  "importModal.useActiveTrack": "Fill from Playing Track",
  "importModal.useDetectedTags": "Use LRC Tags ({title})",
  "importModal.trackTitle": "Track Title",
  "importModal.trackTitlePlaceholder": "Exact song title (required)",
  "importModal.trackArtist": "Artist",
  "importModal.trackArtistPlaceholder": "Artist name (recommended for accurate matching)",
  "importModal.rawLyrics": "Lyrics Content (.lrc or Plain Text)",
  "importModal.rawLyricsPlaceholder":
    "[00:12.00]沈むように溶けてゆくように\n[00:16.50]二人だけの空が広がる夜に",
  "importModal.previewTitle": "Parse Preview",
  "importModal.previewLines": "{count} lines",
  "importModal.previewEmpty": "Load a file or paste lyrics above to validate before saving.",
  "importModal.saveBtn": "Save & Bind Lyrics",
  "importModal.savingBtn": "Saving...",
  "importModal.titleRequired": "Please enter a track title before saving.",
  "importModal.fileReadError": "Could not read file: {error}",

  // AI Explainer panel
  "explainer.title": "AI Line Explainer",
  "explainer.targetLine": "Selected Line",
  "explainer.thinkingTitle": "AI is analyzing this line...",
  "explainer.thinkingSubtitle":
    "Breaking down vocabulary, grammar, and lyrical nuance",
  "explainer.literal": "Literal",
  "explainer.idiomatic": "Idiomatic",
  "explainer.vocabulary": "Vocabulary",
  "explainer.grammar": "Grammar",
  "explainer.culturalNote": "Cultural Note",
  "explainer.fallbackHeading": "Explanation",
  "explainer.emptyHint":
    "Select any lyric line on the left to trigger on-demand LLM analysis.",

  // Appearance & Window Behavior tab
  "appearance.title": "Floating Overlay Appearance",
  "appearance.generalSection": "App Appearance & Behavior",
  "appearance.overlaySection": "Floating Overlay Style",
  "appearance.themeMode": "Color Theme",
  "appearance.themeMode.system": "Follow System",
  "appearance.themeMode.light": "Light",
  "appearance.themeMode.dark": "Dark",
  "appearance.uiLanguage": "Interface Language",
  "appearance.uiLanguage.system": "Follow System",
  "appearance.uiLanguage.zhCN": "简体中文",
  "appearance.uiLanguage.ja": "日本語",
  "appearance.uiLanguage.en": "English",
  "appearance.uiLanguageHint":
    "Controls menus, buttons, and system tray labels independently of lyrics translation language.",
  "appearance.layoutMode": "Overlay Line Layout",
  "appearance.layoutMode.doubleLine": "Double Line (Active + Next preview)",
  "appearance.layoutMode.singleLine": "Single Line (Minimal)",
  "appearance.showFurigana": "Show Japanese Furigana (Ruby)",
  "appearance.showRomaji": "Show Romaji",
  "appearance.showTranslation": "Show Translation",
  "appearance.autoHideWhenPaused": "Auto-hide overlay when paused or stopped",
  "appearance.fontSize": "Font Size ({size}px)",
  "appearance.backgroundOpacity": "Background Opacity ({percent}%)",
  "appearance.unlockHotkey": "Global Unlock Shortcut (current: {hotkey})",
  "appearance.closeBehavior": "Main Window Close Button Behavior",
  "appearance.closeBehavior.hideToTray":
    "Minimize to System Tray (keep floating lyrics)",
  "appearance.closeBehavior.quit": "Quit Application Completely",
  "toast.regionLabel": "Notifications",
  "lyrics.statusPlaying": "Playing",
  "lyrics.statusPaused": "Paused",
  "lyrics.statusStopped": "Idle",
  "lyrics.autoFollow": "Follow Active Line",

  // Network, Annotator, LLM & Translator tab
  "network.proxyTitle": "Global Network Proxy",
  "network.proxyMode": "Proxy Mode",
  "network.proxyMode.system": "System Proxy",
  "network.proxyMode.direct": "Direct (No Proxy)",
  "network.proxyMode.custom": "Custom Proxy",
  "network.proxyScheme.http": "HTTP (HTTP/HTTPS traffic — v2rayN / Clash)",
  "network.proxyScheme.socks5": "SOCKS5 (SOCKS5h — v2rayN / Clash)",
  "network.proxyScheme.https": "HTTPS (TLS-encrypted proxy server)",
  "network.proxyTip":
    "Tip: Local proxy apps on 127.0.0.1 (e.g. v2rayN, Clash) use HTTP or SOCKS5 even when accessing HTTPS websites. Only choose HTTPS if the proxy server itself requires TLS.",
  "network.saveProxy": "Save Proxy",
  "network.testConnectivity": "Test Connectivity",
  "network.testingProxy": "Applying proxy and testing connectivity...",
  "network.connectedIn": "Connected to lrclib.net in {ms} ms",
  "network.invalidProxy": "Invalid proxy config: {error}",
  "network.probeFailed": "Probe failed: {error}",

  "network.annotatorTitle": "Japanese Annotator",
  "network.romajiStyle": "Romaji Style",
  "network.romajiStyle.hepburn": "Modified Hepburn",
  "network.romajiStyle.kunrei": "Kunrei-shiki",
  "network.enableLlmRefinement":
    "Enable LLM Ateji (artistic reading) refinement",
  "network.applyAnnotator": "Apply Annotator Settings",

  "network.llmTitle": "LLM Profile (Line Explainer & LLM Batch Translation)",
  "network.llmProtocol": "Protocol",
  "network.llmProtocol.openAi":
    "OpenAI Compatible (ChatGPT / DeepSeek / Ollama)",
  "network.llmProtocol.gemini": "Google Gemini Native",
  "network.llmProtocol.anthropic": "Anthropic Messages",
  "network.baseUrl": "Base URL",
  "network.model": "Model",
  "network.apiKey": "API Key",
  "network.apiKeyStored": "Stored: {masked}",
  "network.apiKeyKeepPlaceholder": "Leave blank to keep stored key",
  "network.apiKeyEnterPlaceholder": "Enter API key",
  "network.saveLlm": "Save LLM Profile",
  "network.testLlm": "Test LLM",
  "network.testingLlm": "Sending hello probe to LLM...",
  "network.llmConnected": "Connected in {ms} ms · Reply: {reply}",
  "network.llmProbeFailed": "LLM test failed: {error}",

  "network.translatorTitle": "Translation Provider",
  "network.translatorProvider": "Provider",
  "network.translator.none": "Disabled",
  "network.translator.llmBatch":
    "LLM Whole-Song Batch (uses Default LLM Profile)",
  "network.translator.azure": "Azure AI Translator",
  "network.translator.google": "Google Cloud Translation",
  "network.translator.deepL": "DeepL API",
  "network.targetLang": "Target Language",
  "network.azureRegion": "Azure Region",
  "network.translatorApiKey": "Translator API Key",
  "network.storedInKeychain": "Stored in Keychain",
  "network.saveTranslator": "Save Translator",

  "network.lyricsSourcesTitle": "Lyrics Sources & Priority",
  "network.lyricsSourcesDesc":
    "Sources are queried from top to bottom (#1 first) whenever a track has no manual lyrics. Add custom HTTP adapters following docs/lyrics-provider-spec.md.",
  "network.lyricsSourcesAddBtn": "Add Custom Source",
  "network.lyricsSourcesSaveBtn": "Save Sources & Order",
  "network.lyricsSourcesBuiltIn": "Built-in",
  "network.lyricsSourcesCustom": "Custom HTTP",
  "network.lyricsSourcesMoveUp": "Move up",
  "network.lyricsSourcesMoveDown": "Move down",
  "network.lyricsSourcesEdit": "Edit",
  "network.lyricsSourcesTest": "Test",
  "network.lyricsSourcesFormAddTitle": "New Custom Lyrics Source",
  "network.lyricsSourcesFormEditTitle": "Edit Custom Lyrics Source",
  "network.lyricsSourcesName": "Display Name",
  "network.lyricsSourcesNamePlaceholder": "e.g. My Local Lyrics Adapter",
  "network.lyricsSourcesBaseUrl": "Base URL (HTTP Protocol v1)",
  "network.lyricsSourcesBaseUrlPlaceholder": "http://127.0.0.1:8787",
  "network.lyricsSourcesAuthHeader": "Custom Auth Header (Optional)",
  "network.lyricsSourcesAuthHeaderPlaceholder": "Leave blank for Authorization: Bearer",
  "network.lyricsSourcesApiKey": "API Key (Optional)",
  "network.lyricsSourcesSupportsSearch":
    "Supports manual search (/v1/search & /v1/lyrics/{id})",
  "network.lyricsSourcesConfirmBtn": "Apply to List",
  "network.lyricsSourcesTesting": "Probing lyrics source...",
  "network.lyricsSourcesTestMatched":
    "OK ({ms} ms) · {count} lines ({mode}) · {sample}",
  "network.lyricsSourcesTestNoMatch":
    "Reachable ({ms} ms) · Protocol OK (no match for probe track)",
  "network.lyricsSourcesTestFailed": "Test failed: {error}",
  "network.lyricsSourcesInvalidForm": "Display name and valid http(s) Base URL are required.",

  // Assets & Storage tab
  "assets.autoTitle": "Automatic Dictionary Management",
  "assets.autoDesc":
    "Dictionaries are loaded automatically when a Japanese song needs Furigana, cached for instant replay, and released from memory once idle.",
  "assets.autoLoadToggle":
    "Automatically load dictionary for Japanese songs (Recommended)",
  "assets.idleUnloadLabel": "Auto-release dictionary memory when idle",
  "assets.idleUnload.60": "After 1 minute",
  "assets.idleUnload.300": "After 5 minutes (Recommended)",
  "assets.idleUnload.900": "After 15 minutes",
  "assets.idleUnload.0": "Keep in memory (Never auto-unload)",
  "assets.dictionariesTitle": "Japanese Dictionaries",
  "assets.status.loaded": "Active in memory",
  "assets.status.installed": "Ready on disk (auto-loads on demand)",
  "assets.status.loading": "Loading...",
  "assets.status.verifying": "Extracting & verifying...",
  "assets.status.downloading": "Downloading...",
  "assets.status.failed": "Failed: {reason}",
  "assets.status.notInstalled": "Not installed",
  "assets.downloadProgress": "Downloading: {downloaded}{total} ({speed}/s)",
  "assets.downloadBtn": "Download ({size})",
  "assets.setDefaultBtn": "Set as Default",
  "assets.uninstallBtn": "Uninstall",
  "assets.advancedSummary": "Advanced manual memory controls",
  "assets.preloadBtn": "Preload {id}",
  "assets.releaseBtn": "Release {id} from RAM",
  "assets.storageTitle": "Storage Breakdown",
  "assets.storageCache": "Cache (cache.db)",
  "assets.storageUserdata": "User Data (userdata.db)",
  "assets.storageAssets": "Assets (assets_dir)",
  "assets.clearCacheBtn": "Clear Disposable Cache",
  "assets.manualLyricsTitle": "Imported Custom Lyrics",
  "assets.manualLyricsDesc":
    "Saved in protected userdata.db (L0a priority) and never removed when clearing disposable cache.",
  "assets.manualLyricsEmpty":
    "No custom lyrics imported yet. Use \"Import LRC\" to bind local .lrc files to any song.",
  "assets.manualLyricsUnknownTrack": "Legacy Entry ({fp})",
  "assets.manualLyricsLineCount": "{count} lines",

  // Built-in dictionary catalog localization
  "asset.ja-ipadic-v1.name": "Japanese Dictionary (IPADIC Compact)",
  "asset.ja-ipadic-v1.desc":
    "Lightweight MeCab IPADIC dictionary (~12 MB) for fast offline Furigana and Romaji on desktop and mobile.",
  "asset.ja-unidic-cwj-v1.name": "Japanese Dictionary (UniDic CWJ)",
  "asset.ja-unidic-cwj-v1.desc":
    "Modern UniDic dictionary with stronger coverage of contemporary Japanese and colloquial song lyrics.",

  // Status banner notifications
  "banner.manualSearchFailed": "Manual search failed: {error}",
  "banner.selectedLyrics": "Selected lyrics: {title} ({artist})",
  "banner.bindLyricsFailed": "Failed to bind lyrics: {error}",
  "banner.manualLyricsImported": "Imported custom lyrics for {title} ({count} lines).",
  "banner.manualLyricsImportFailed": "Failed to import lyrics: {error}",
  "banner.manualLyricsDeleted": "Removed custom lyrics.",
  "banner.manualLyricsDeleteFailed": "Failed to remove custom lyrics: {error}",
  "banner.lineCorrectionSaved": "Saved correction for line #{num}.",
  "banner.lineCorrectionFailed": "Failed to save line correction: {error}",
  "banner.lineCorrectionReset": "Reset corrections for line #{num}.",
  "banner.lineCorrectionResetFailed": "Failed to reset line corrections: {error}",
  "banner.proxySaved": "Network proxy updated and persisted.",
  "banner.annotatorSaved": "Japanese dictionary & annotator settings applied.",
  "banner.llmSaved":
    "LLM profile saved (API key stored in OS Credential Manager).",
  "banner.translatorSaved": "Translation provider saved.",
  "banner.lyricsProvidersSaved": "Lyrics sources and priority order saved.",
  "banner.lyricsProvidersSaveFailed": "Failed to save lyrics sources: {error}",
  "banner.cacheCleared": "Cleared {scope} cache.",
  "banner.actionCompleted": "{action} completed.",
  "banner.actionFailed": "{action} failed: {error}",
  "banner.actionDownload": "Download {name}",
  "banner.actionCancelDownload": "Cancel {name}",
  "banner.actionSetDefault": "Set {name} as default",
  "banner.actionUninstall": "Uninstall {name}",
  "banner.actionLoad": "Load {name}",
  "banner.actionRelease": "Release {name}",

  // Overlay window
  "overlay.waitingMedia": "Waiting for media playback...",
  "overlay.earlierTitle": "Lyrics earlier (-200ms)",
  "overlay.laterTitle": "Lyrics later (+200ms)",
  "overlay.lock": "Lock",
  "overlay.lockTitle": "Lock overlay ({hotkey} to unlock)",
  "overlay.settings": "Settings",
  "overlay.searchingLyrics": "Searching lyrics...",
  "overlay.plainLyricsOnly":
    "Plain lyrics only (no timestamps) — use manual search in Settings to switch",
  "overlay.ready": "LyricsAnywhere Ready",
  "overlay.mockMode": "Mock Mode",
  "overlay.mockPlay": "Play",
  "overlay.mockPause": "Pause",
  "overlay.mockNext": "Next Track",
  "overlay.mockRapidSkip": "Rapid Skip (250ms)",

  // CoreError codes
  "error.INVALID_CONFIG": "Invalid configuration",
  "error.STORAGE_ERROR": "Local storage error",
  "error.NETWORK_ERROR": "Network request failed",
  "error.PROXY_ERROR": "Failed to connect through configured proxy server",
  "error.PROVIDER_ERROR": "Upstream provider returned an error",
  "error.RATE_LIMITED": "Rate limited by upstream service",
  "error.UNAUTHORIZED": "Authentication failed (check API key)",
  "error.LYRICS_NOT_FOUND": "No matching lyrics found for this track",
  "error.LYRICS_PARSE_ERROR": "Failed to parse lyrics content",
  "error.ASSET_ERROR": "Asset operation failed",
  "error.DICTIONARY_NOT_READY": "Japanese dictionary is not ready yet",
  "error.CANCELLED": "Operation cancelled",
  "error.INTERNAL_ERROR": "Internal error",
} as const;

export type MessageKey = keyof typeof en;
export type MessageCatalog = Record<MessageKey, string>;
