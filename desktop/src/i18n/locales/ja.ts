import type { MessageCatalog } from "./en";

/**
 * Japanese (`ja`) UI message catalog.
 */
export const ja: MessageCatalog = {
  // App & Navigation
  "app.name": "LyricsAnywhere",
  "nav.ariaLabel": "メインナビゲーション",
  "nav.lyrics": "歌詞と AI 解説",
  "nav.appearance": "オーバーレイと外観",
  "nav.network": "プロキシと AI 設定",
  "nav.assets": "辞書とストレージ",

  // Sidebar quick actions
  "sidebar.lockOverlay": "オーバーレイを固定",
  "sidebar.unlockOverlay": "固定を解除",
  "sidebar.hideOverlay": "オーバーレイを非表示",
  "sidebar.showOverlay": "オーバーレイを表示",
  "sidebar.quit": "LyricsAnywhere を終了",
  "sidebar.quitTitle":
    "アプリを完全に終了します（メイン画面と歌詞オーバーレイの両方を閉じます）",
  "sidebar.mockPlayPause": "モック再生 / 一時停止",
  "sidebar.mockNextTrack": "モック次の曲",

  // Common actions & states
  "common.dismiss": "閉じる",
  "common.cancel": "キャンセル",
  "common.save": "保存",
  "common.search": "検索",
  "common.searching": "検索中...",
  "common.working": "処理中...",
  "common.default": "既定",
  "common.synced": "同期歌詞",
  "common.plain": "テキスト",

  // Lyrics & Manual Search panel
  "lyrics.noActiveTrack": "再生中のトラックがありません",
  "lyrics.startPlayingHint":
    "お使いのプレーヤーで楽曲を再生してください（Spotify、Edge、Apple Music など）",
  "lyrics.offsetEarlier": "-200ms",
  "lyrics.offsetLater": "+200ms",
  "lyrics.offsetMs": "{ms}ms",
  "lyrics.refetch": "再取得",
  "lyrics.manualSearchPlaceholder": "キーワードで歌詞を手動検索...",
  "lyrics.emptyHint":
    "歌詞が読み込まれたら、任意の行をクリックして語彙や文法を解説できます。",

  // AI Explainer panel
  "explainer.title": "AI 歌詞解説",
  "explainer.literal": "直訳",
  "explainer.idiomatic": "意訳",
  "explainer.vocabulary": "語彙",
  "explainer.grammar": "文法ポイント",
  "explainer.culturalNote": "背景・ニュアンス",
  "explainer.emptyHint":
    "左側の歌詞行をクリックすると、AI による詳細な解説が表示されます。",

  // Appearance & Window Behavior tab
  "appearance.title": "歌詞オーバーレイの外観",
  "appearance.uiLanguage": "表示言語",
  "appearance.uiLanguage.system": "システムに従う",
  "appearance.uiLanguage.zhCN": "简体中文",
  "appearance.uiLanguage.ja": "日本語",
  "appearance.uiLanguage.en": "English",
  "appearance.uiLanguageHint":
    "画面のラベルやタスクトレイの表示言語を変更します（歌詞の翻訳先言語とは独立しています）。",
  "appearance.showFurigana": "ふりがな（ルビ）を表示",
  "appearance.showRomaji": "ローマ字を表示",
  "appearance.showTranslation": "翻訳を表示",
  "appearance.autoHideWhenPaused": "一時停止・停止中はオーバーレイを自動で隠す",
  "appearance.fontSize": "フォントサイズ（{size}px）",
  "appearance.backgroundOpacity": "背景の不透明度（{percent}%）",
  "appearance.unlockHotkey": "グローバル固定解除ショートカット（現在：{hotkey}）",
  "appearance.closeBehavior": "メイン画面の閉じるボタンの動作",
  "appearance.closeBehavior.hideToTray":
    "システムトレイに最小化（オーバーレイを維持）",
  "appearance.closeBehavior.quit": "アプリを完全に終了",

  // Network, Annotator, LLM & Translator tab
  "network.proxyTitle": "グローバルネットワークプロキシ",
  "network.proxyMode": "プロキシモード",
  "network.proxyMode.system": "システムプロキシを使用",
  "network.proxyMode.direct": "直接接続（プロキシなし）",
  "network.proxyMode.custom": "カスタムプロキシ",
  "network.proxyScheme.http": "HTTP（HTTP/HTTPS 通信対応 — v2rayN / Clash）",
  "network.proxyScheme.socks5": "SOCKS5（SOCKS5h — v2rayN / Clash）",
  "network.proxyScheme.https": "HTTPS（TLS 暗号化プロキシサーバー用）",
  "network.proxyTip":
    "ヒント：127.0.0.1 のローカルプロキシ（v2rayN、Clash など）は HTTPS サイトへ接続する場合でも HTTP または SOCKS5 を選択してください。HTTPS はプロキシ自体が TLS を要求する場合のみ使用します。",
  "network.saveProxy": "プロキシを保存",
  "network.testConnectivity": "接続テスト",
  "network.testingProxy": "プロキシを適用して接続を確認しています...",
  "network.connectedIn": "lrclib.net へ接続成功（{ms} ms）",
  "network.invalidProxy": "プロキシ設定が無効です：{error}",
  "network.probeFailed": "接続テストに失敗しました：{error}",

  "network.annotatorTitle": "日本語ルビ・ローマ字設定",
  "network.romajiStyle": "ローマ字表記方式",
  "network.romajiStyle.hepburn": "修正ヘボン式（Modified Hepburn）",
  "network.romajiStyle.kunrei": "訓令式（Kunrei-shiki）",
  "network.enableLlmRefinement": "AI による当て字・特殊読みの補正を有効にする",
  "network.applyAnnotator": "注音設定を適用",

  "network.llmTitle": "LLM プロファイル（歌詞解説・一括翻訳用）",
  "network.llmProtocol": "プロトコル",
  "network.llmProtocol.openAi": "OpenAI 互換（ChatGPT / DeepSeek / Ollama）",
  "network.llmProtocol.gemini": "Google Gemini ネイティブ",
  "network.llmProtocol.anthropic": "Anthropic Messages",
  "network.baseUrl": "ベース URL",
  "network.model": "モデル名",
  "network.apiKey": "API キー",
  "network.apiKeyStored": "保存済み：{masked}",
  "network.apiKeyKeepPlaceholder": "空欄のままにすると保存済みのキーを維持します",
  "network.apiKeyEnterPlaceholder": "API キーを入力",
  "network.saveLlm": "LLM プロファイルを保存",

  "network.translatorTitle": "翻訳プロバイダー",
  "network.translatorProvider": "翻訳サービス",
  "network.translator.none": "無効",
  "network.translator.llmBatch":
    "LLM 一括翻訳（既定の LLM プロファイルを使用）",
  "network.translator.azure": "Azure AI Translator",
  "network.translator.google": "Google Cloud Translation",
  "network.translator.deepL": "DeepL API",
  "network.targetLang": "翻訳先の言語",
  "network.azureRegion": "Azure リージョン",
  "network.translatorApiKey": "翻訳 API キー",
  "network.storedInKeychain": "OS の資格情報マネージャーに保存済み",
  "network.saveTranslator": "翻訳設定を保存",

  // Assets & Storage tab
  "assets.autoTitle": "日本語辞書の自動メモリ管理",
  "assets.autoDesc":
    "日本語楽曲のふりがな生成時に辞書を自動で読み込み、結果をローカルキャッシュします。アイドル状態が続くと自動でメモリを解放します。",
  "assets.autoLoadToggle": "日本語楽曲の再生時に辞書を自動で読み込む（推奨）",
  "assets.idleUnloadLabel": "アイドル時に自動でメモリを解放",
  "assets.idleUnload.60": "1 分後",
  "assets.idleUnload.300": "5 分後（推奨）",
  "assets.idleUnload.900": "15 分後",
  "assets.idleUnload.0": "メモリに常駐（自動解放しない）",
  "assets.dictionariesTitle": "日本語辞書",
  "assets.status.loaded": "メモリ上に展開済み",
  "assets.status.installed": "ディスクに保存済み（必要時に自動読み込み）",
  "assets.status.loading": "読み込み中...",
  "assets.status.verifying": "展開および検証中...",
  "assets.status.downloading": "ダウンロード中...",
  "assets.status.failed": "失敗：{reason}",
  "assets.status.notInstalled": "未インストール",
  "assets.downloadProgress": "ダウンロード中：{downloaded}{total}（{speed}/s）",
  "assets.downloadBtn": "ダウンロード（{size}）",
  "assets.setDefaultBtn": "既定に設定",
  "assets.uninstallBtn": "アンインストール",
  "assets.advancedSummary": "高度な手動メモリ操作",
  "assets.preloadBtn": "{id} を手動で先読み",
  "assets.releaseBtn": "{id} をメモリから解放",
  "assets.storageTitle": "ストレージ使用量",
  "assets.storageCache": "キャッシュ（cache.db）",
  "assets.storageUserdata": "ユーザーデータ（userdata.db）",
  "assets.storageAssets": "辞書アセット（assets_dir）",
  "assets.clearCacheBtn": "一時キャッシュを削除",

  // Built-in dictionary catalog localization
  "asset.ja-ipadic-v1.name": "日本語辞書（IPADIC 軽量版）",
  "asset.ja-ipadic-v1.desc":
    "軽量な MeCab IPADIC 辞書（約 12 MB）。デスクトップ・モバイルで高速にオフラインのふりがな・ローマ字を生成します。",
  "asset.ja-unidic-cwj-v1.name": "日本語辞書（UniDic CWJ 現代語）",
  "asset.ja-unidic-cwj-v1.desc":
    "現代日本語や口語的な歌詞の語彙・読みに強い高精度 UniDic 辞書です。",

  // Status banner notifications
  "banner.manualSearchFailed": "手動検索に失敗しました：{error}",
  "banner.selectedLyrics": "歌詞を選択しました：{title}（{artist}）",
  "banner.bindLyricsFailed": "歌詞の紐付けに失敗しました：{error}",
  "banner.proxySaved": "ネットワークプロキシ設定を保存しました。",
  "banner.annotatorSaved": "日本語辞書・注音設定を適用しました。",
  "banner.llmSaved":
    "LLM プロファイルを保存しました（API キーは OS の資格情報マネージャーに保管されます）。",
  "banner.translatorSaved": "翻訳プロバイダー設定を保存しました。",
  "banner.cacheCleared": "{scope} キャッシュを削除しました。",
  "banner.actionCompleted": "{action}が完了しました。",
  "banner.actionFailed": "{action}に失敗しました：{error}",
  "banner.actionDownload": "{name} のダウンロード",
  "banner.actionCancelDownload": "{name} のダウンロード中止",
  "banner.actionSetDefault": "{name} を既定辞書に設定",
  "banner.actionUninstall": "{name} のアンインストール",
  "banner.actionLoad": "{name} の読み込み",
  "banner.actionRelease": "{name} のメモリ解放",

  // Overlay window
  "overlay.waitingMedia": "メディアの再生を待機しています...",
  "overlay.earlierTitle": "歌詞を 0.2 秒早く（-200ms）",
  "overlay.laterTitle": "歌詞を 0.2 秒遅く（+200ms）",
  "overlay.lock": "固定",
  "overlay.lockTitle": "オーバーレイを固定（{hotkey} で解除）",
  "overlay.settings": "設定",
  "overlay.searchingLyrics": "歌詞を検索中...",
  "overlay.ready": "LyricsAnywhere 待機中",
  "overlay.mockMode": "モックモード",
  "overlay.mockPlay": "再生",
  "overlay.mockPause": "一時停止",
  "overlay.mockNext": "次の曲",
  "overlay.mockRapidSkip": "連続スキップ（250ms）",

  // CoreError codes
  "error.INVALID_CONFIG": "設定内容が無効です",
  "error.STORAGE_ERROR": "ローカルストレージエラーが発生しました",
  "error.NETWORK_ERROR": "ネットワーク通信に失敗しました",
  "error.PROXY_ERROR": "設定されたプロキシサーバー経由で接続できませんでした",
  "error.PROVIDER_ERROR": "外部プロバイダーからエラーが返されました",
  "error.RATE_LIMITED": "リクエスト制限に達しました。しばらく待ってから再試行してください",
  "error.UNAUTHORIZED": "認証に失敗しました（API キーを確認してください）",
  "error.LYRICS_NOT_FOUND": "この楽曲に一致する歌詞が見つかりませんでした",
  "error.LYRICS_PARSE_ERROR": "歌詞データの解析に失敗しました",
  "error.ASSET_ERROR": "アセット処理に失敗しました",
  "error.DICTIONARY_NOT_READY": "日本語辞書の準備ができていません",
  "error.CANCELLED": "処理がキャンセルされました",
  "error.INTERNAL_ERROR": "内部エラーが発生しました",
};
