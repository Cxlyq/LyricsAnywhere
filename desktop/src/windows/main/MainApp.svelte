<script lang="ts">
  import { getDesktopBridge } from "../../bridge/client";
  import LineCorrectionModal, {
    type CorrectionFocusSection,
  } from "../../components/LineCorrectionModal.svelte";
  import ManualLyricsImportModal from "../../components/ManualLyricsImportModal.svelte";
  import ToastHost, {
    type ToastItem,
    type ToastTone,
  } from "../../components/ToastHost.svelte";
  import { i18n } from "../../i18n/index.svelte";
  import { assetsStore } from "../../state/assets.svelte";
  import { explainerStore } from "../../state/explainer.svelte";
  import {
    applyAccentColor,
    applyThemeMode,
    overlayStore,
  } from "../../state/overlay.svelte";
  import { playbackStore } from "../../state/playback.svelte";
  import type {
    CacheScope,
    CoreError,
    LlmKind,
    LyricLine,
    LyricsProviderConfig,
    LyricsProviderKind,
    LyricsSearchCandidate,
    ManualLyricsSummary,
    ProxyConfig,
    RomajiStyle,
    TranslatorConfig,
  } from "../../types/core";
  import type {
    AccentColor,
    CloseBehavior,
    CoreSettingsView,
    DesktopUiSettings,
    ThemeMode,
    UiLocalePreference,
  } from "../../types/desktop";

  type TabId = "lyrics" | "appearance" | "network" | "assets";
  type TranslatorMode = "none" | "llmBatch" | "azure" | "google" | "deepL";

  const ACCENT_PRESETS: readonly {
    id: AccentColor;
    swatch: string;
    labelKey:
      | "appearance.accent.indigo"
      | "appearance.accent.sky"
      | "appearance.accent.emerald"
      | "appearance.accent.teal"
      | "appearance.accent.rose"
      | "appearance.accent.amber"
      | "appearance.accent.graphite";
  }[] = [
    { id: "indigo", swatch: "#4f46e5", labelKey: "appearance.accent.indigo" },
    { id: "sky", swatch: "#0284c7", labelKey: "appearance.accent.sky" },
    { id: "emerald", swatch: "#059669", labelKey: "appearance.accent.emerald" },
    { id: "teal", swatch: "#0d9488", labelKey: "appearance.accent.teal" },
    { id: "rose", swatch: "#e11d48", labelKey: "appearance.accent.rose" },
    { id: "amber", swatch: "#d97706", labelKey: "appearance.accent.amber" },
    { id: "graphite", swatch: "#475569", labelKey: "appearance.accent.graphite" },
  ];

  const bridge = getDesktopBridge();

  let activeTab = $state<TabId>("lyrics");
  let coreSettings = $state<CoreSettingsView | null>(null);
  let connectivityMsg = $state<string>("");
  let connectivityTone = $state<"idle" | "ok" | "err">("idle");
  let llmProbeMsg = $state<string>("");
  let llmProbeTone = $state<"idle" | "ok" | "err">("idle");
  let isProbingLlm = $state<boolean>(false);

  // Floating toast queue (replaces layout-shifting top banner)
  let toasts = $state<ToastItem[]>([]);
  let toastSeq = 0;
  let toastPaused = $state(false);

  // Independent lyrics list scroll container & auto-follow state
  let lyricScrollEl = $state<HTMLDivElement | null>(null);
  let autoFollowActive = $state(true);
  let lastAutoScrolledKey = "";

  // Network & Annotator form state
  let proxyMode = $state<ProxyConfig["mode"]>("system");
  let proxyScheme = $state<"http" | "https" | "socks5">("socks5");
  let proxyHost = $state<string>("127.0.0.1");
  let proxyPort = $state<number>(10808);
  let targetLang = $state<string>("zh-CN");
  let romajiStyle = $state<RomajiStyle>("hepburn");
  let autoLoadOnJapaneseTrack = $state<boolean>(true);
  let enableLlmRefinement = $state<boolean>(true);
  let preferredDictionaryId = $state<string | undefined>(undefined);
  let idleUnloadSecs = $state<number>(300);

  // LLM Profile form state (secrets stored in OS Credential Manager)
  let llmKind = $state<LlmKind>("openAiCompatible");
  let llmBaseUrl = $state<string>("https://api.openai.com/v1");
  let llmModel = $state<string>("gpt-4.1-mini");
  let llmApiKey = $state<string>("");
  let llmKeyMasked = $state<string | undefined>(undefined);

  // Active translator form state
  let translatorMode = $state<TranslatorMode>("none");
  let translatorApiKey = $state<string>("");
  let translatorRegion = $state<string>("eastasia");
  let translatorHasKey = $state<boolean>(false);

  // Lyrics sources & priority state
  interface LyricsProviderDraft {
    id: string;
    displayName: string;
    kind: LyricsProviderKind;
    enabled: boolean;
    baseUrl: string;
    authHeaderName: string;
    apiKey: string;
    hasApiKey: boolean;
    apiKeyMasked?: string;
    supportsSearch: boolean;
  }

  let lyricsProvidersDraft = $state<LyricsProviderDraft[]>([]);
  let showProviderForm = $state<boolean>(false);
  let editingProviderId = $state<string | null>(null);
  let providerFormName = $state<string>("");
  let providerFormBaseUrl = $state<string>("");
  let providerFormAuthHeader = $state<string>("");
  let providerFormApiKey = $state<string>("");
  let providerFormSupportsSearch = $state<boolean>(true);
  let providerFormHasKey = $state<boolean>(false);
  let providerFormKeyMasked = $state<string | undefined>(undefined);
  let providerProbeStatus = $state<
    Record<string, { tone: "idle" | "ok" | "err"; msg: string }>
  >({});

  // Manual search, custom lyrics import, & right-click line correction state
  let searchKeyword = $state<string>("");
  let searchCandidates = $state<LyricsSearchCandidate[]>([]);
  let isSearching = $state<boolean>(false);
  let searchAnchorEl = $state<HTMLDivElement | null>(null);
  let importModalOpen = $state<boolean>(false);
  let manualLyricsList = $state<ManualLyricsSummary[]>([]);

  let userOverrideLines = $state<number[]>([]);
  let lineContextMenu = $state<{
    line: LyricLine;
    x: number;
    y: number;
  } | null>(null);
  let contextMenuEl = $state<HTMLDivElement | null>(null);
  let correctionModalOpen = $state<boolean>(false);
  let correctionTargetLine = $state<LyricLine | null>(null);
  let correctionFocusSection = $state<CorrectionFocusSection>("all");

  let playbackStatus = $derived(playbackStore.syncSnapshot?.status ?? "stopped");
  let activeLineIndex = $derived(playbackStore.syncSnapshot?.activeLineIndex);
  let sidebarCollapsed = $derived(Boolean(overlayStore.uiSettings.sidebarCollapsed));
  let explanationHasStructured = $derived(
    Boolean(
      explainerStore.explanation &&
        (explainerStore.explanation.literalTranslation.trim() ||
          explainerStore.explanation.idiomaticTranslation.trim() ||
          explainerStore.explanation.vocabulary.length > 0 ||
          explainerStore.explanation.grammarPoints.length > 0),
    ),
  );
  let currentTabTitle = $derived(
    activeTab === "lyrics"
      ? i18n.t("nav.lyrics")
      : activeTab === "appearance"
        ? i18n.t("nav.appearance")
        : activeTab === "network"
          ? i18n.t("nav.network")
          : i18n.t("nav.assets"),
  );

  function pushToast(message: string, tone: ToastTone = "info"): void {
    const id = ++toastSeq;
    toasts = [...toasts.slice(-2), { id, message, tone }];
  }

  function dismissToast(id: number): void {
    toasts = toasts.filter((item) => item.id !== id);
  }

  // Auto-dismiss oldest toast after 4.5s unless hovered or keyboard-focused
  $effect(() => {
    if (toasts.length === 0 || toastPaused) return;
    const oldestId = toasts[0].id;
    const timer = window.setTimeout(() => {
      dismissToast(oldestId);
    }, 4500);
    return () => window.clearTimeout(timer);
  });

  // Light-dismiss search candidate popover on outside click or Escape key
  $effect(() => {
    if (searchCandidates.length === 0) return;

    const handlePointerDown = (event: PointerEvent) => {
      const target = event.target as Node | null;
      if (searchAnchorEl && target && searchAnchorEl.contains(target)) {
        return;
      }
      searchCandidates = [];
    };

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        searchCandidates = [];
      }
    };

    window.addEventListener("pointerdown", handlePointerDown, true);
    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("pointerdown", handlePointerDown, true);
      window.removeEventListener("keydown", handleKeyDown);
    };
  });

  // Dismiss stale manual search candidates & context menu when active track changes
  $effect(() => {
    void playbackStore.activeTrackFingerprint;
    searchCandidates = [];
    lineContextMenu = null;
  });

  // Load user-edited override line indices whenever active lyric document changes
  $effect(() => {
    const docId = playbackStore.lyrics?.id;
    if (!docId) {
      userOverrideLines = [];
      return;
    }
    let cancelled = false;
    void bridge
      .listUserOverrideLines(docId)
      .then((indices) => {
        if (!cancelled) {
          userOverrideLines = indices;
        }
      })
      .catch(() => {
        if (!cancelled) {
          userOverrideLines = [];
        }
      });
    return () => {
      cancelled = true;
    };
  });

  // Light-dismiss right-click line context menu on outside click, Escape, or resize
  $effect(() => {
    if (!lineContextMenu) return;

    const handlePointerDown = (event: PointerEvent) => {
      const target = event.target as Node | null;
      if (contextMenuEl && target && contextMenuEl.contains(target)) {
        return;
      }
      lineContextMenu = null;
    };

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        lineContextMenu = null;
      }
    };

    const handleDismiss = () => {
      lineContextMenu = null;
    };

    window.addEventListener("pointerdown", handlePointerDown, true);
    window.addEventListener("keydown", handleKeyDown);
    window.addEventListener("resize", handleDismiss);
    window.addEventListener("blur", handleDismiss);
    return () => {
      window.removeEventListener("pointerdown", handlePointerDown, true);
      window.removeEventListener("keydown", handleKeyDown);
      window.removeEventListener("resize", handleDismiss);
      window.removeEventListener("blur", handleDismiss);
    };
  });

  // Smoothly auto-center active lyric line inside its independent scroll container
  $effect(() => {
    if (activeTab !== "lyrics" || !autoFollowActive) return;
    const idx = activeLineIndex;
    const trackKey = playbackStore.activeTrackFingerprint ?? "";
    const container = lyricScrollEl;
    if (idx === undefined || !container) return;

    const scrollKey = `${trackKey}:${idx}`;
    if (scrollKey === lastAutoScrolledKey) return;
    lastAutoScrolledKey = scrollKey;

    const target = container.querySelector<HTMLElement>(`[data-line-index="${idx}"]`);
    if (target) {
      target.scrollIntoView({ behavior: "smooth", block: "center" });
    }
  });

  function scrollToActiveLine(): void {
    autoFollowActive = true;
    const idx = activeLineIndex;
    const container = lyricScrollEl;
    if (idx === undefined || !container) return;
    const target = container.querySelector<HTMLElement>(`[data-line-index="${idx}"]`);
    target?.scrollIntoView({ behavior: "smooth", block: "center" });
  }

  function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  }

  function hydrateSettingsForm(settingsView: CoreSettingsView): void {
    coreSettings = settingsView;
    targetLang = settingsView.targetLang;
    romajiStyle = settingsView.annotator.romajiStyle;
    autoLoadOnJapaneseTrack = settingsView.annotator.autoLoadOnJapaneseTrack;
    enableLlmRefinement = settingsView.annotator.enableLlmRefinement;
    preferredDictionaryId = settingsView.annotator.preferredDictionaryId;
    idleUnloadSecs = settingsView.annotator.idleUnloadSecs;
    proxyMode = settingsView.network.proxy.mode;
    if (settingsView.network.proxy.mode === "custom") {
      proxyScheme = settingsView.network.proxy.scheme;
      proxyHost = settingsView.network.proxy.host;
      proxyPort = settingsView.network.proxy.port;
    }

    const defaultProfile =
      settingsView.llmProfiles.find((p) => p.id === settingsView.defaultLlmProfileId) ??
      settingsView.llmProfiles[0];
    if (defaultProfile) {
      llmKind = defaultProfile.kind;
      llmBaseUrl = defaultProfile.baseUrl;
      llmModel = defaultProfile.model;
      llmKeyMasked = defaultProfile.apiKeyMasked;
      llmApiKey = "";
    }

    const activeTr = settingsView.activeTranslator;
    if (!activeTr) {
      translatorMode = "none";
      translatorHasKey = false;
    } else if (activeTr.provider === "llmBatch") {
      translatorMode = "llmBatch";
      translatorHasKey = true;
    } else if (activeTr.provider === "azure") {
      translatorMode = "azure";
      translatorRegion = activeTr.region;
      translatorHasKey = activeTr.hasApiKey;
    } else if (activeTr.provider === "google") {
      translatorMode = "google";
      translatorHasKey = activeTr.hasApiKey;
    } else if (activeTr.provider === "deepL") {
      translatorMode = "deepL";
      translatorHasKey = activeTr.hasApiKey;
    } else {
      translatorMode = "none";
      translatorHasKey = false;
    }

    lyricsProvidersDraft = [...(settingsView.lyricsProviders ?? [])]
      .sort((a, b) => a.priority - b.priority)
      .map((p) => ({
        id: p.id,
        displayName: p.displayName,
        kind: p.kind,
        enabled: p.enabled,
        baseUrl: p.baseUrl ?? (p.kind === "builtInLrclib" ? "https://lrclib.net" : ""),
        authHeaderName: p.authHeaderName ?? "",
        apiKey: "",
        hasApiKey: p.hasApiKey,
        apiKeyMasked: p.apiKeyMasked,
        supportsSearch: p.supportsSearch,
      }));
  }

  $effect(() => {
    let active = true;
    let unsubCore: (() => void) | null = null;
    let unsubDesktop: (() => void) | null = null;

    void (async () => {
      unsubCore = await bridge.onCoreEvent((evt) => {
        playbackStore.handleCoreEvent(evt);
        explainerStore.handleCoreEvent(evt);
        assetsStore.handleCoreEvent(evt);
        if (evt.event === "errorOccurred" && evt.payload.code !== "LYRICS_NOT_FOUND") {
          pushToast(i18n.tError(evt.payload), "error");
        }
        if (
          evt.event === "assetStateChanged" &&
          (evt.payload.state.status === "installed" ||
            evt.payload.state.status === "loaded" ||
            evt.payload.state.status === "notInstalled")
        ) {
          void bridge
            .getStorageStats()
            .then((nextStats) => assetsStore.setStorageStats(nextStats))
            .catch(() => {});
        }
      });
      unsubDesktop = await bridge.onDesktopEvent((evt) => {
        overlayStore.handleDesktopEvent(evt);
      });

      const [bootstrap, settingsView, assetList, stats, savedManual] = await Promise.all([
        bridge.getBootstrapState(),
        bridge.getCoreSettingsView(),
        bridge.listAssets(),
        bridge.getStorageStats(),
        bridge.listManualLyrics(),
      ]);

      if (!active) return;

      overlayStore.hydrate(bootstrap);
      playbackStore.hydrate(bootstrap);
      assetsStore.setAssets(assetList);
      assetsStore.setStorageStats(stats);
      manualLyricsList = savedManual;
      hydrateSettingsForm(settingsView);
    })();

    return () => {
      active = false;
      unsubCore?.();
      unsubDesktop?.();
    };
  });

  async function requestExplain(line: LyricLine): Promise<void> {
    if (!playbackStore.lyrics || !playbackStore.activeTrack) return;
    if (explainerStore.isStreaming && explainerStore.activeRequestId) {
      void bridge.cancelExplain(explainerStore.activeRequestId);
    }
    const lines = playbackStore.lyrics.lines;
    const pos = lines.findIndex((item) => item.index === line.index);
    const prevLines = lines.slice(Math.max(0, pos - 2), pos).map((l) => l.text);
    const nextLines = lines.slice(pos + 1, pos + 3).map((l) => l.text);
    const requestId = `req-${Date.now()}-${line.index}`;

    explainerStore.startRequest(requestId, line);
    try {
      await bridge.explainLine({
        requestId,
        lyricDocId: playbackStore.lyrics.id,
        track: playbackStore.activeTrack,
        targetLineIndex: line.index,
        targetLine: line.text,
        prevLines,
        nextLines,
        targetLang,
        stream: true,
      });
    } catch (err) {
      explainerStore.fail(requestId, err as CoreError);
    }
  }

  async function runManualSearch(): Promise<void> {
    const keyword = searchKeyword.trim() || playbackStore.activeTrack?.title || "";
    if (!keyword) return;
    isSearching = true;
    try {
      searchCandidates = await bridge.searchLyricsManual({
        keyword,
        artist: playbackStore.activeTrack?.artist,
      });
    } catch (err) {
      pushToast(
        i18n.t("banner.manualSearchFailed", { error: i18n.tError(err) }),
        "error",
      );
    } finally {
      isSearching = false;
    }
  }

  async function bindCandidate(candidate: LyricsSearchCandidate): Promise<void> {
    if (!playbackStore.activeTrack) return;
    try {
      await bridge.selectLyricsCandidate(
        playbackStore.activeTrack,
        candidate.sourceProvider,
        candidate.candidateId,
      );
      searchCandidates = [];
      pushToast(
        i18n.t("banner.selectedLyrics", {
          title: candidate.title,
          artist: candidate.artist,
        }),
        "success",
      );
    } catch (err) {
      pushToast(
        i18n.t("banner.bindLyricsFailed", { error: i18n.tError(err) }),
        "error",
      );
    }
  }

  async function saveUiPatch(patch: Partial<DesktopUiSettings>): Promise<void> {
    const next: DesktopUiSettings = { ...overlayStore.uiSettings, ...patch };
    if (patch.uiLocale) {
      i18n.setPreference(patch.uiLocale);
    }
    if (patch.themeMode) {
      applyThemeMode(patch.themeMode);
    }
    if (patch.accentColor) {
      applyAccentColor(patch.accentColor);
    }
    await bridge.updateUiSettings(next);
  }

  function toggleSidebar(): void {
    void saveUiPatch({ sidebarCollapsed: !sidebarCollapsed });
  }

  async function buildCurrentNetConfig() {
    if (!coreSettings) return null;
    const proxy: ProxyConfig =
      proxyMode === "custom"
        ? {
            mode: "custom",
            scheme: proxyScheme,
            host: proxyHost.trim(),
            port: Number(proxyPort),
          }
        : { mode: proxyMode };

    return {
      ...coreSettings.network,
      proxy,
    };
  }

  async function saveProxy(): Promise<boolean> {
    const nextCfg = await buildCurrentNetConfig();
    if (!nextCfg) return false;
    try {
      await bridge.updateNetworkConfig(nextCfg);
      hydrateSettingsForm(await bridge.getCoreSettingsView());
      pushToast(i18n.t("banner.proxySaved"), "success");
      return true;
    } catch (err) {
      connectivityTone = "err";
      connectivityMsg = i18n.t("network.invalidProxy", { error: i18n.tError(err) });
      return false;
    }
  }

  async function probeProxy(): Promise<void> {
    connectivityTone = "idle";
    connectivityMsg = i18n.t("network.testingProxy");
    const saved = await saveProxy();
    if (!saved) return;
    try {
      const latency = await bridge.testConnectivity("https://lrclib.net");
      connectivityTone = "ok";
      connectivityMsg = i18n.t("network.connectedIn", { ms: latency });
    } catch (err) {
      connectivityTone = "err";
      connectivityMsg = i18n.t("network.probeFailed", { error: i18n.tError(err) });
    }
  }

  async function saveAnnotator(
    patch?: Partial<{
      autoLoadOnJapaneseTrack: boolean;
      preferredDictionaryId: string | undefined;
      idleUnloadSecs: number;
    }>,
  ): Promise<void> {
    if (!coreSettings) return;
    const nextAutoLoad = patch?.autoLoadOnJapaneseTrack ?? autoLoadOnJapaneseTrack;
    const nextPreferred =
      patch && "preferredDictionaryId" in patch
        ? patch.preferredDictionaryId
        : preferredDictionaryId;
    const nextIdle = patch?.idleUnloadSecs ?? idleUnloadSecs;

    await bridge.updateAnnotatorConfig({
      ...coreSettings.annotator,
      romajiStyle,
      autoLoadOnJapaneseTrack: nextAutoLoad,
      enableLlmRefinement,
      preferredDictionaryId: nextPreferred,
      idleUnloadSecs: Number(nextIdle),
    });
    hydrateSettingsForm(await bridge.getCoreSettingsView());
    pushToast(i18n.t("banner.annotatorSaved"), "success");
  }

  function buildCurrentLlmProfile() {
    return {
      id: coreSettings?.defaultLlmProfileId ?? "default-llm",
      displayName: llmModel.trim() || "Default LLM",
      kind: llmKind,
      baseUrl: llmBaseUrl.trim(),
      apiKey: llmApiKey.trim(),
      model: llmModel.trim(),
      temperature: 0.3,
    };
  }

  async function saveLlmProfile(): Promise<void> {
    const profile = buildCurrentLlmProfile();
    await bridge.saveLlmProfiles([profile], profile.id);
    llmApiKey = "";
    hydrateSettingsForm(await bridge.getCoreSettingsView());
    pushToast(i18n.t("banner.llmSaved"), "success");
  }

  async function probeLlm(): Promise<void> {
    if (isProbingLlm) return;
    isProbingLlm = true;
    llmProbeTone = "idle";
    llmProbeMsg = i18n.t("network.testingLlm");
    try {
      const result = await bridge.testLlmConnectivity(buildCurrentLlmProfile());
      llmProbeTone = "ok";
      llmProbeMsg = i18n.t("network.llmConnected", {
        ms: result.latencyMs,
      });
    } catch (err) {
      llmProbeTone = "err";
      llmProbeMsg = i18n.t("network.llmProbeFailed", {
        error: i18n.tError(err),
      });
    } finally {
      isProbingLlm = false;
    }
  }

  async function saveTranslator(): Promise<void> {
    let config: TranslatorConfig | undefined;
    if (translatorMode === "llmBatch") {
      config = {
        provider: "llmBatch",
        llmProfileId: coreSettings?.defaultLlmProfileId ?? "default-llm",
        includeRubyRefinement: enableLlmRefinement,
      };
    } else if (translatorMode === "azure") {
      config = {
        provider: "azure",
        apiKey: translatorApiKey.trim(),
        region: translatorRegion.trim() || "eastasia",
      };
    } else if (translatorMode === "google") {
      config = {
        provider: "google",
        apiKey: translatorApiKey.trim(),
      };
    } else if (translatorMode === "deepL") {
      config = {
        provider: "deepL",
        apiKey: translatorApiKey.trim(),
      };
    }

    await bridge.saveActiveTranslator(config, targetLang.trim() || "zh-CN");
    translatorApiKey = "";
    hydrateSettingsForm(await bridge.getCoreSettingsView());
    pushToast(i18n.t("banner.translatorSaved"), "success");
  }

  function toLyricsProviderConfig(
    draft: LyricsProviderDraft,
    priority: number,
  ): LyricsProviderConfig {
    return {
      id: draft.id,
      displayName: draft.displayName.trim(),
      kind: draft.kind,
      enabled: draft.enabled,
      priority,
      baseUrl: draft.baseUrl.trim() || undefined,
      authHeaderName: draft.authHeaderName.trim() || undefined,
      apiKey: draft.apiKey.trim() || undefined,
      supportsSearch: draft.supportsSearch,
    };
  }

  async function saveLyricsProvidersList(
    drafts: LyricsProviderDraft[] = lyricsProvidersDraft,
  ): Promise<boolean> {
    try {
      const payload = drafts.map((item, idx) => toLyricsProviderConfig(item, idx));
      await bridge.saveLyricsProviders(payload);
      hydrateSettingsForm(await bridge.getCoreSettingsView());
      pushToast(i18n.t("banner.lyricsProvidersSaved"), "success");
      return true;
    } catch (err) {
      pushToast(
        i18n.t("banner.lyricsProvidersSaveFailed", { error: i18n.tError(err) }),
        "error",
      );
      return false;
    }
  }

  function moveLyricsProvider(index: number, delta: -1 | 1): void {
    const target = index + delta;
    if (target < 0 || target >= lyricsProvidersDraft.length) return;
    const copy = [...lyricsProvidersDraft];
    const [moved] = copy.splice(index, 1);
    copy.splice(target, 0, moved);
    lyricsProvidersDraft = copy;
  }

  function openAddLyricsProviderForm(): void {
    editingProviderId = null;
    providerFormName = "";
    providerFormBaseUrl = "";
    providerFormAuthHeader = "";
    providerFormApiKey = "";
    providerFormSupportsSearch = true;
    providerFormHasKey = false;
    providerFormKeyMasked = undefined;
    showProviderForm = true;
  }

  function openEditLyricsProviderForm(item: LyricsProviderDraft): void {
    editingProviderId = item.id;
    providerFormName = item.displayName;
    providerFormBaseUrl = item.baseUrl;
    providerFormAuthHeader = item.authHeaderName;
    providerFormApiKey = "";
    providerFormSupportsSearch = item.supportsSearch;
    providerFormHasKey = item.hasApiKey;
    providerFormKeyMasked = item.apiKeyMasked;
    showProviderForm = true;
  }

  async function applyLyricsProviderForm(): Promise<void> {
    const cleanName = providerFormName.trim();
    const cleanUrl = providerFormBaseUrl.trim();
    if (!cleanName || !/^https?:\/\//i.test(cleanUrl)) {
      pushToast(i18n.t("network.lyricsSourcesInvalidForm"), "error");
      return;
    }

    let nextList: LyricsProviderDraft[];
    if (editingProviderId) {
      nextList = lyricsProvidersDraft.map((item) =>
        item.id === editingProviderId
          ? {
              ...item,
              displayName: cleanName,
              baseUrl: cleanUrl,
              authHeaderName: providerFormAuthHeader.trim(),
              apiKey: providerFormApiKey.trim(),
              supportsSearch: providerFormSupportsSearch,
            }
          : item,
      );
    } else {
      const slug = cleanName
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, "-")
        .replace(/^-+|-+$/g, "")
        .slice(0, 20);
      const id = `custom-${slug || "source"}-${Date.now().toString(36).slice(-4)}`;
      nextList = [
        ...lyricsProvidersDraft,
        {
          id,
          displayName: cleanName,
          kind: "customHttp",
          enabled: true,
          baseUrl: cleanUrl,
          authHeaderName: providerFormAuthHeader.trim(),
          apiKey: providerFormApiKey.trim(),
          hasApiKey: Boolean(providerFormApiKey.trim()),
          supportsSearch: providerFormSupportsSearch,
        },
      ];
    }

    const ok = await saveLyricsProvidersList(nextList);
    if (ok) {
      showProviderForm = false;
      editingProviderId = null;
    }
  }

  async function deleteCustomLyricsProvider(id: string): Promise<void> {
    const nextList = lyricsProvidersDraft.filter((item) => item.id !== id);
    await saveLyricsProvidersList(nextList);
  }

  async function probeLyricsProvider(item: LyricsProviderDraft, index: number): Promise<void> {
    providerProbeStatus = {
      ...providerProbeStatus,
      [item.id]: { tone: "idle", msg: i18n.t("network.lyricsSourcesTesting") },
    };
    try {
      const res = await bridge.testLyricsProvider(toLyricsProviderConfig(item, index));
      const msg = res.matched
        ? i18n.t("network.lyricsSourcesTestMatched", { ms: res.latencyMs })
        : i18n.t("network.lyricsSourcesTestNoMatch", { ms: res.latencyMs });
      providerProbeStatus = {
        ...providerProbeStatus,
        [item.id]: { tone: "ok", msg },
      };
    } catch (err) {
      providerProbeStatus = {
        ...providerProbeStatus,
        [item.id]: {
          tone: "err",
          msg: i18n.t("network.lyricsSourcesTestFailed", { error: i18n.tError(err) }),
        },
      };
    }
  }

  async function refreshManualLyricsAndStorage(): Promise<void> {
    try {
      const [savedManual, stats] = await Promise.all([
        bridge.listManualLyrics(),
        bridge.getStorageStats(),
      ]);
      manualLyricsList = savedManual;
      assetsStore.setStorageStats(stats);
    } catch {
      // Non-fatal UI refresh failure.
    }
  }

  function isLineEdited(lineIndex: number): boolean {
    return (
      userOverrideLines.includes(lineIndex) ||
      playbackStore.annotationByLine.get(lineIndex)?.source === "userEdited"
    );
  }

  function clampContextMenuPos(clientX: number, clientY: number): { x: number; y: number } {
    const menuWidth = 228;
    const menuHeight = 218;
    const margin = 10;
    const maxX = Math.max(margin, window.innerWidth - menuWidth - margin);
    const maxY = Math.max(margin, window.innerHeight - menuHeight - margin);
    return {
      x: Math.min(Math.max(margin, clientX), maxX),
      y: Math.min(Math.max(margin, clientY), maxY),
    };
  }

  function openLineContextMenu(event: MouseEvent, line: LyricLine): void {
    event.preventDefault();
    event.stopPropagation();
    const pos = clampContextMenuPos(event.clientX, event.clientY);
    lineContextMenu = { line, ...pos };
  }

  function openLineContextMenuFromButton(event: MouseEvent, line: LyricLine): void {
    event.stopPropagation();
    const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const pos = clampContextMenuPos(rect.right - 220, rect.bottom + 4);
    lineContextMenu = { line, ...pos };
  }

  function openCorrectionModal(
    line: LyricLine,
    section: CorrectionFocusSection = "all",
  ): void {
    lineContextMenu = null;
    correctionTargetLine = line;
    correctionFocusSection = section;
    correctionModalOpen = true;
  }

  async function refreshUserOverridesForDoc(docId?: string): Promise<void> {
    const targetId = docId ?? playbackStore.lyrics?.id;
    if (!targetId) {
      userOverrideLines = [];
      return;
    }
    try {
      userOverrideLines = await bridge.listUserOverrideLines(targetId);
    } catch {
      // Non-fatal UI refresh failure.
    }
  }

  function handleLineCorrectionSaved(
    lineIndex: number,
    updatedDoc: { id: string },
  ): void {
    pushToast(
      i18n.t("banner.lineCorrectionSaved", { num: lineIndex + 1 }),
      "success",
    );
    void refreshUserOverridesForDoc(updatedDoc.id);
    void refreshManualLyricsAndStorage();
  }

  function handleLineCorrectionReset(lineIndex: number): void {
    pushToast(
      i18n.t("banner.lineCorrectionReset", { num: lineIndex + 1 }),
      "success",
    );
    void refreshUserOverridesForDoc();
    void refreshManualLyricsAndStorage();
  }

  async function quickResetLineFromMenu(lineIndex: number): Promise<void> {
    const docId = playbackStore.lyrics?.id;
    lineContextMenu = null;
    if (!docId) return;
    try {
      await bridge.resetLineOverrides(docId, lineIndex);
      handleLineCorrectionReset(lineIndex);
    } catch (err) {
      pushToast(
        i18n.t("banner.lineCorrectionResetFailed", { error: i18n.tError(err) }),
        "error",
      );
    }
  }

  function handleManualLyricsImported(doc: { lines: LyricLine[] }, importedTitle: string): void {
    pushToast(
      i18n.t("banner.manualLyricsImported", {
        title: importedTitle,
        count: doc.lines.length,
      }),
      "success",
    );
    void refreshManualLyricsAndStorage();
  }

  async function removeManualLyrics(trackFingerprint: string): Promise<void> {
    try {
      await bridge.deleteManualLyrics(trackFingerprint);
      pushToast(i18n.t("banner.manualLyricsDeleted"), "success");
      await refreshManualLyricsAndStorage();
    } catch (err) {
      pushToast(
        i18n.t("banner.manualLyricsDeleteFailed", { error: i18n.tError(err) }),
        "error",
      );
    }
  }

  async function handleClearCache(scope: CacheScope): Promise<void> {
    await bridge.clearCache(scope);
    assetsStore.setStorageStats(await bridge.getStorageStats());
    pushToast(i18n.t("banner.cacheCleared", { scope }), "success");
  }

  async function runAssetAction(
    label: string,
    action: () => Promise<unknown>,
  ): Promise<void> {
    try {
      await action();
      assetsStore.setStorageStats(await bridge.getStorageStats());
      pushToast(i18n.t("banner.actionCompleted", { action: label }), "success");
    } catch (err) {
      pushToast(
        i18n.t("banner.actionFailed", {
          action: label,
          error: i18n.tError(err),
        }),
        "error",
      );
    }
  }
</script>

<div class={["app-shell", { "sidebar-collapsed": sidebarCollapsed }]}>
  <!-- Fixed Left Navigation Sidebar (manually collapsible or auto-collapses on narrow viewports) -->
  <aside class="sidebar">
    <div class="brand">
      <div class="brand-mark" aria-hidden="true">
        <svg viewBox="0 0 24 24" width="18" height="18" fill="none">
          <path
            d="M4 14v-4m4 7V7m4 11V6m4 9V9m4 5v-4"
            stroke="currentColor"
            stroke-width="2.1"
            stroke-linecap="round"
          />
        </svg>
      </div>
      <div class="brand-copy">
        <h1>{i18n.t("app.name")}</h1>
      </div>
    </div>

    <nav class="nav-list la-scroll" aria-label={i18n.t("nav.ariaLabel")}>
      <button
        type="button"
        class={["nav-item", { active: activeTab === "lyrics" }]}
        title={i18n.t("nav.lyrics")}
        aria-label={i18n.t("nav.lyrics")}
        onclick={() => (activeTab = "lyrics")}
      >
        <svg class="nav-icon" viewBox="0 0 20 20" width="18" height="18" fill="none" aria-hidden="true">
          <path
            d="M4 6h12M4 10h9M4 14h6m5-2.5 1.8 1.8m0-1.8L15 13.3"
            stroke="currentColor"
            stroke-width="1.6"
            stroke-linecap="round"
          />
        </svg>
        <span class="nav-label">{i18n.t("nav.lyrics")}</span>
      </button>

      <button
        type="button"
        class={["nav-item", { active: activeTab === "appearance" }]}
        title={i18n.t("nav.appearance")}
        aria-label={i18n.t("nav.appearance")}
        onclick={() => (activeTab = "appearance")}
      >
        <svg class="nav-icon" viewBox="0 0 20 20" width="18" height="18" fill="none" aria-hidden="true">
          <rect
            x="3"
            y="4"
            width="14"
            height="12"
            rx="2.5"
            stroke="currentColor"
            stroke-width="1.6"
          />
          <path d="M6.5 11.5h7M8 8.5h4" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
        </svg>
        <span class="nav-label">{i18n.t("nav.appearance")}</span>
      </button>

      <button
        type="button"
        class={["nav-item", { active: activeTab === "network" }]}
        title={i18n.t("nav.network")}
        aria-label={i18n.t("nav.network")}
        onclick={() => (activeTab = "network")}
      >
        <svg class="nav-icon" viewBox="0 0 20 20" width="18" height="18" fill="none" aria-hidden="true">
          <circle cx="10" cy="10" r="6.8" stroke="currentColor" stroke-width="1.6" />
          <path
            d="M3.6 10h12.8M10 3.2c1.9 2 1.9 11.6 0 13.6M10 3.2c-1.9 2-1.9 11.6 0 13.6"
            stroke="currentColor"
            stroke-width="1.4"
          />
        </svg>
        <span class="nav-label">{i18n.t("nav.network")}</span>
      </button>

      <button
        type="button"
        class={["nav-item", { active: activeTab === "assets" }]}
        title={i18n.t("nav.assets")}
        aria-label={i18n.t("nav.assets")}
        onclick={() => (activeTab = "assets")}
      >
        <svg class="nav-icon" viewBox="0 0 20 20" width="18" height="18" fill="none" aria-hidden="true">
          <path
            d="M4.5 5.2A2.2 2.2 0 0 1 6.7 3h8.8v14H6.7a2.2 2.2 0 0 1-2.2-2.2V5.2Z"
            stroke="currentColor"
            stroke-width="1.6"
            stroke-linejoin="round"
          />
          <path d="M7.5 7h5M7.5 10h4" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
        </svg>
        <span class="nav-label">{i18n.t("nav.assets")}</span>
      </button>
    </nav>

    <div class="sidebar-footer">
      <button
        type="button"
        class={["dock-btn", { active: overlayStore.windowState.locked }]}
        title={overlayStore.windowState.locked
          ? i18n.t("sidebar.unlockOverlay")
          : i18n.t("sidebar.lockOverlay")}
        aria-label={overlayStore.windowState.locked
          ? i18n.t("sidebar.unlockOverlay")
          : i18n.t("sidebar.lockOverlay")}
        onclick={() => void bridge.setOverlayLocked(!overlayStore.windowState.locked)}
      >
        <svg class="nav-icon" viewBox="0 0 20 20" width="16" height="16" fill="none" aria-hidden="true">
          <rect x="4.5" y="9" width="11" height="7.5" rx="2" stroke="currentColor" stroke-width="1.6" />
          <path
            d={overlayStore.windowState.locked
              ? "M7 9V6.8a3 3 0 0 1 6 0V9"
              : "M7 9V6.8a3 3 0 0 1 5.7-1.2"}
            stroke="currentColor"
            stroke-width="1.6"
            stroke-linecap="round"
          />
        </svg>
        <span class="nav-label">
          {overlayStore.windowState.locked
            ? i18n.t("sidebar.unlockOverlay")
            : i18n.t("sidebar.lockOverlay")}
        </span>
      </button>

      <button
        type="button"
        class="dock-btn"
        title={overlayStore.windowState.visible
          ? i18n.t("sidebar.hideOverlay")
          : i18n.t("sidebar.showOverlay")}
        aria-label={overlayStore.windowState.visible
          ? i18n.t("sidebar.hideOverlay")
          : i18n.t("sidebar.showOverlay")}
        onclick={() => void bridge.setOverlayVisible(!overlayStore.windowState.visible)}
      >
        <svg class="nav-icon" viewBox="0 0 20 20" width="16" height="16" fill="none" aria-hidden="true">
          <path
            d="M2.5 10s2.8-4.8 7.5-4.8S17.5 10 17.5 10s-2.8 4.8-7.5 4.8S2.5 10 2.5 10Z"
            stroke="currentColor"
            stroke-width="1.6"
          />
          <circle cx="10" cy="10" r="2.1" stroke="currentColor" stroke-width="1.6" />
        </svg>
        <span class="nav-label">
          {overlayStore.windowState.visible
            ? i18n.t("sidebar.hideOverlay")
            : i18n.t("sidebar.showOverlay")}
        </span>
      </button>

      {#if bridge.isMock && bridge.mockControls}
        <div class="sidebar-divider"></div>
        <button
          type="button"
          class="dock-btn"
          title={i18n.t("sidebar.mockPlayPause")}
          onclick={() => bridge.mockControls?.togglePlayPause()}
        >
          <span class="nav-label">{i18n.t("sidebar.mockPlayPause")}</span>
        </button>
        <button
          type="button"
          class="dock-btn"
          title={i18n.t("sidebar.mockNextTrack")}
          onclick={() => bridge.mockControls?.nextTrack()}
        >
          <span class="nav-label">{i18n.t("sidebar.mockNextTrack")}</span>
        </button>
      {/if}

      <div class="sidebar-divider"></div>

      <button
        type="button"
        class="dock-btn danger"
        title={i18n.t("sidebar.quitTitle")}
        aria-label={i18n.t("sidebar.quit")}
        onclick={() => void bridge.quitApp()}
      >
        <svg class="nav-icon" viewBox="0 0 20 20" width="16" height="16" fill="none" aria-hidden="true">
          <path
            d="M10 3.2v6.2M6.2 5.4a6 6 0 1 0 7.6 0"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
          />
        </svg>
        <span class="nav-label">{i18n.t("sidebar.quit")}</span>
      </button>
    </div>
  </aside>

  <!-- Right Workspace Column: Fixed Top Context Header + Independently Scrollable Body -->
  <div class="workspace-col">
    <header class="topbar">
      <div class="topbar-title-group">
        <button
          type="button"
          class="sidebar-toggle-btn"
          title={sidebarCollapsed ? i18n.t("sidebar.expand") : i18n.t("sidebar.collapse")}
          aria-label={sidebarCollapsed ? i18n.t("sidebar.expand") : i18n.t("sidebar.collapse")}
          aria-expanded={!sidebarCollapsed}
          onclick={toggleSidebar}
        >
          <svg viewBox="0 0 20 20" width="17" height="17" fill="none" aria-hidden="true">
            <rect
              x="2.8"
              y="3.8"
              width="14.4"
              height="12.4"
              rx="2.4"
              stroke="currentColor"
              stroke-width="1.5"
            />
            <path d="M7.5 4v12" stroke="currentColor" stroke-width="1.5" />
          </svg>
        </button>
        <h2 class="page-title">{currentTabTitle}</h2>
      </div>

      <div class="now-playing-pill">
        <span class={["status-dot", { playing: playbackStatus === "playing" }]}></span>
        {#if playbackStore.activeTrack}
          <span class="np-text">
            <strong>{playbackStore.activeTrack.title}</strong>
            <span class="np-sep">—</span>
            <span class="np-artist">{playbackStore.activeTrack.artist}</span>
          </span>
        {:else}
          <span class="np-idle">
            {playbackStatus === "playing"
              ? i18n.t("lyrics.statusPlaying")
              : playbackStatus === "paused"
                ? i18n.t("lyrics.statusPaused")
                : i18n.t("lyrics.statusStopped")}
          </span>
        {/if}
      </div>
    </header>

    <main class="workspace-body">
      {#if activeTab === "lyrics"}
        <section class="split-view">
          <!-- Left Pane: Track Controls + Independent Scrollable Lyric Stream -->
          <div class="pane lyrics-pane">
            <div class="pane-head lyrics-pane-head">
              <div class="track-meta">
                <div class="track-title-row">
                  <h3>{playbackStore.activeTrack?.title ?? i18n.t("lyrics.noActiveTrack")}</h3>
                  {#if playbackStore.lyrics}
                    <span class={["tag-pill", { accent: playbackStore.lyrics.isSynced }]}>
                      {playbackStore.lyrics.isSynced
                        ? i18n.t("common.synced")
                        : i18n.t("common.plain")}
                    </span>
                    {#if playbackStore.lyrics.sourceProvider === "manual"}
                      <span class="tag-pill success">{i18n.t("common.manual")}</span>
                    {/if}
                  {/if}
                </div>
                <p class="muted">
                  {playbackStore.activeTrack?.artist ?? i18n.t("lyrics.startPlayingHint")}
                </p>
              </div>

              <div class="pane-actions">
                <div class="pill-segment">
                  <button
                    type="button"
                    class="pill-seg-btn"
                    onclick={() => void bridge.adjustOffset(-200)}
                  >
                    {i18n.t("lyrics.offsetEarlier")}
                  </button>
                  <span class="pill-seg-value">
                    {i18n.t("lyrics.offsetMs", {
                      ms: playbackStore.syncSnapshot?.appliedOffsetMs ?? 0,
                    })}
                  </span>
                  <button
                    type="button"
                    class="pill-seg-btn"
                    onclick={() => void bridge.adjustOffset(200)}
                  >
                    {i18n.t("lyrics.offsetLater")}
                  </button>
                </div>

                {#if !playbackStore.activeTrack}
                  <button
                    type="button"
                    class="btn-ghost"
                    onclick={() => (importModalOpen = true)}
                  >
                    {i18n.t("lyrics.importBtn")}
                  </button>
                {/if}
              </div>
            </div>

            {#if playbackStore.activeTrack}
              <div class="search-anchor" bind:this={searchAnchorEl}>
                <div class="search-bar">
                  <input
                    type="text"
                    bind:value={searchKeyword}
                    placeholder={i18n.t("lyrics.manualSearchPlaceholder")}
                    onkeydown={(e) => {
                      if (e.key === "Enter") void runManualSearch();
                    }}
                  />
                  <button
                    type="button"
                    class="btn-secondary compact-btn"
                    disabled={isSearching}
                    onclick={() => void runManualSearch()}
                  >
                    {isSearching ? i18n.t("common.searching") : i18n.t("common.search")}
                  </button>
                  <button
                    type="button"
                    class="btn-ghost compact-btn"
                    onclick={() => void bridge.refetchLyrics(true)}
                  >
                    {i18n.t("lyrics.refetch")}
                  </button>
                  {#if playbackStore.lyrics?.sourceProvider === "manual"}
                    <button
                      type="button"
                      class="btn-ghost compact-btn"
                      title={i18n.t("lyrics.revertManualTitle")}
                      onclick={() =>
                        playbackStore.lyrics &&
                        void removeManualLyrics(playbackStore.lyrics.trackFingerprint)}
                    >
                      {i18n.t("lyrics.revertManualBtn")}
                    </button>
                  {/if}
                  <button
                    type="button"
                    class="btn-ghost compact-btn"
                    onclick={() => (importModalOpen = true)}
                  >
                    {i18n.t("lyrics.importBtn")}
                  </button>
                </div>

                {#if searchCandidates.length > 0}
                  <div class="candidate-popover" role="region" aria-label={i18n.t("common.search")}>
                    <div class="candidate-popover-head">
                      <span class="section-kicker">{searchCandidates.length}</span>
                      <button
                        type="button"
                        class="popover-close-btn"
                        aria-label={i18n.t("common.dismiss")}
                        title={i18n.t("common.dismiss")}
                        onclick={() => (searchCandidates = [])}
                      >
                        ×
                      </button>
                    </div>
                    <div class="candidate-popover-list la-scroll">
                      {#each searchCandidates as cand (cand.candidateId)}
                        <button
                          type="button"
                          class="candidate-row"
                          onclick={() => void bindCandidate(cand)}
                        >
                          <span class="lyric-main">
                            {cand.title} — {cand.artist}
                            <span class={["tag-pill", { accent: cand.isSynced }]}>
                              {cand.isSynced ? i18n.t("common.synced") : i18n.t("common.plain")}
                            </span>
                          </span>
                          <span class="lyric-sub">{cand.album ?? cand.sourceProvider}</span>
                        </button>
                      {/each}
                    </div>
                  </div>
                {/if}
              </div>
            {/if}

            <div class="lyric-scroll-wrap">
              <div
                bind:this={lyricScrollEl}
                class="pane-scroll la-scroll"
                onscroll={() => {
                  if (lineContextMenu) lineContextMenu = null;
                }}
                onwheel={() => {
                  if (autoFollowActive) autoFollowActive = false;
                }}
              >
                {#if playbackStore.lyrics}
                  <ul class="lyric-list">
                    {#each playbackStore.lyrics.lines as line (line.index)}
                      <li data-line-index={line.index} class="lyric-item">
                        <button
                          type="button"
                          class={[
                            "lyric-row",
                            {
                              current: activeLineIndex === line.index,
                              selected: explainerStore.targetLineIndex === line.index,
                            },
                          ]}
                          onclick={() => void requestExplain(line)}
                          oncontextmenu={(e) => openLineContextMenu(e, line)}
                        >
                          <span class="lyric-main-row">
                            <span class="lyric-main">{line.text}</span>
                            {#if isLineEdited(line.index)}
                              <span class="tag-pill accent edited-pill">
                                {i18n.t("common.edited")}
                              </span>
                            {/if}
                          </span>
                          {#if playbackStore.translationByLine.get(line.index)}
                            <span class="lyric-sub">
                              {playbackStore.translationByLine.get(line.index)}
                            </span>
                          {/if}
                        </button>
                        <button
                          type="button"
                          class="lyric-more-btn"
                          aria-label={i18n.t("lyrics.lineActionsTitle")}
                          title={i18n.t("lyrics.lineActionsTitle")}
                          onclick={(e) => openLineContextMenuFromButton(e, line)}
                        >
                          ⋯
                        </button>
                      </li>
                    {/each}
                  </ul>
                {:else}
                  <div class="empty-state">
                    <p class="muted">{i18n.t("lyrics.emptyHint")}</p>
                  </div>
                {/if}
              </div>

              {#if !autoFollowActive && activeLineIndex !== undefined}
                <button
                  type="button"
                  class="floating-follow-pill"
                  onclick={scrollToActiveLine}
                >
                  {i18n.t("lyrics.autoFollow")}
                </button>
              {/if}
            </div>
          </div>

          <!-- Right Pane: Independent Scrollable AI Line Explainer -->
          <div class="pane explainer-pane">
            <div class="pane-head">
              <h3>{i18n.t("explainer.title")}</h3>
              {#if explainerStore.isStreaming && explainerStore.activeRequestId}
                <button
                  type="button"
                  class="btn-ghost"
                  onclick={() => void bridge.cancelExplain(explainerStore.activeRequestId!)}
                >
                  {i18n.t("common.cancel")}
                </button>
              {/if}
            </div>

            <div class="pane-scroll la-scroll">
              {#if explainerStore.isStreaming}
                <div class="explain-stack">
                  {#if explainerStore.targetLineText}
                    <div class="explain-target-quote">
                      <span class="section-kicker">{i18n.t("explainer.targetLine")}</span>
                      <p>{explainerStore.targetLineText}</p>
                    </div>
                  {/if}

                  <div class="thinking-card" role="status" aria-live="polite">
                    <div class="thinking-header">
                      <div class="thinking-orb" aria-hidden="true">
                        <svg class="thinking-sparkle" viewBox="0 0 24 24" width="18" height="18" fill="none">
                          <path
                            d="M12 2.5C13.1 7.6 16.4 10.9 21.5 12C16.4 13.1 13.1 16.4 12 21.5C10.9 16.4 7.6 13.1 2.5 12C7.6 10.9 10.9 7.6 12 2.5Z"
                            fill="currentColor"
                          />
                        </svg>
                      </div>
                      <div class="thinking-copy">
                        <strong class="thinking-title">{i18n.t("explainer.thinkingTitle")}</strong>
                        <span class="muted">{i18n.t("explainer.thinkingSubtitle")}</span>
                      </div>
                    </div>

                    <div class="shimmer-stack" aria-hidden="true">
                      <div class="shimmer-line w-85"></div>
                      <div class="shimmer-line w-100"></div>
                      <div class="shimmer-line w-65"></div>
                    </div>
                  </div>
                </div>
              {:else if explainerStore.error}
                <div class="explain-stack">
                  {#if explainerStore.targetLineText}
                    <div class="explain-target-quote">
                      <span class="section-kicker">{i18n.t("explainer.targetLine")}</span>
                      <p>{explainerStore.targetLineText}</p>
                    </div>
                  {/if}
                  <div class="alert-error">{i18n.tError(explainerStore.error)}</div>
                  {#if explainerStore.lastRequestedLine}
                    <div class="action-row">
                      <button
                        type="button"
                        class="btn-secondary"
                        onclick={() =>
                          explainerStore.lastRequestedLine &&
                          void requestExplain(explainerStore.lastRequestedLine)}
                      >
                        {i18n.t("common.retry")}
                      </button>
                    </div>
                  {/if}
                </div>
              {:else if explainerStore.explanation}
                <div class="explain-stack">
                  {#if explainerStore.targetLineText}
                    <div class="explain-target-quote">
                      <span class="section-kicker">{i18n.t("explainer.targetLine")}</span>
                      <p>{explainerStore.targetLineText}</p>
                    </div>
                  {/if}

                  {#if explainerStore.explanation.literalTranslation.trim()}
                    <div class="explain-block">
                      <span class="section-kicker">{i18n.t("explainer.literal")}</span>
                      <p>{explainerStore.explanation.literalTranslation}</p>
                    </div>
                  {/if}

                  {#if explainerStore.explanation.idiomaticTranslation.trim()}
                    <div class="explain-block accent">
                      <span class="section-kicker">{i18n.t("explainer.idiomatic")}</span>
                      <p>{explainerStore.explanation.idiomaticTranslation}</p>
                    </div>
                  {/if}

                  {#if explainerStore.explanation.vocabulary.length > 0}
                    <div class="explain-section">
                      <h4>{i18n.t("explainer.vocabulary")}</h4>
                      <ul class="detail-list">
                        {#each explainerStore.explanation.vocabulary as item (item.surface)}
                          <li>
                            <div class="vocab-head">
                              <strong>{item.surface}</strong>
                              <span class="tag-pill">{item.reading}</span>
                            </div>
                            <span class="muted">{item.meaning}</span>
                          </li>
                        {/each}
                      </ul>
                    </div>
                  {/if}

                  {#if explainerStore.explanation.grammarPoints.length > 0}
                    <div class="explain-section">
                      <h4>{i18n.t("explainer.grammar")}</h4>
                      <ul class="detail-list">
                        {#each explainerStore.explanation.grammarPoints as gp (gp.pattern)}
                          <li>
                            <div class="vocab-head">
                              <strong>{gp.pattern}</strong>
                              {#if gp.jlptLevel}
                                <span class="tag-pill accent">{gp.jlptLevel}</span>
                              {/if}
                            </div>
                            <span class="muted">{gp.explanation}</span>
                          </li>
                        {/each}
                      </ul>
                    </div>
                  {/if}

                  {#if explainerStore.explanation.culturalNote}
                    <div class="explain-block">
                      <span class="section-kicker">{i18n.t("explainer.culturalNote")}</span>
                      <p>{explainerStore.explanation.culturalNote}</p>
                    </div>
                  {/if}

                  {#if !explanationHasStructured && explainerStore.explanation.rawMarkdown.trim()}
                    <div class="explain-block">
                      <span class="section-kicker">{i18n.t("explainer.fallbackHeading")}</span>
                      <pre class="stream-box">{explainerStore.explanation.rawMarkdown}</pre>
                    </div>
                  {/if}
                </div>
              {:else}
                <div class="empty-state">
                  <p class="muted">{i18n.t("explainer.emptyHint")}</p>
                </div>
              {/if}
            </div>
          </div>
        </section>
      {:else if activeTab === "appearance"}
        <div class="settings-scroll la-scroll">
          <div class="settings-column">
            <section class="card form-stack">
              <h3>{i18n.t("appearance.generalSection")}</h3>

              <div class="field">
                <span class="field-label">{i18n.t("appearance.themeMode")}</span>
                <div class="segmented-control" role="group" aria-label={i18n.t("appearance.themeMode")}>
                  {#each ["system", "light", "dark"] as mode (mode)}
                    <button
                      type="button"
                      class={[
                        "segment-option",
                        { active: overlayStore.uiSettings.themeMode === mode },
                      ]}
                      onclick={() => void saveUiPatch({ themeMode: mode as ThemeMode })}
                    >
                      {mode === "system"
                        ? i18n.t("appearance.themeMode.system")
                        : mode === "light"
                          ? i18n.t("appearance.themeMode.light")
                          : i18n.t("appearance.themeMode.dark")}
                    </button>
                  {/each}
                </div>
              </div>

              <div class="field">
                <span class="field-label">{i18n.t("appearance.accentColor")}</span>
                <div
                  class="accent-swatch-row"
                  role="radiogroup"
                  aria-label={i18n.t("appearance.accentColor")}
                >
                  {#each ACCENT_PRESETS as preset (preset.id)}
                    <button
                      type="button"
                      role="radio"
                      aria-checked={(overlayStore.uiSettings.accentColor ?? "indigo") === preset.id}
                      class={[
                        "accent-swatch-btn",
                        { active: (overlayStore.uiSettings.accentColor ?? "indigo") === preset.id },
                      ]}
                      title={i18n.t(preset.labelKey)}
                      aria-label={i18n.t(preset.labelKey)}
                      onclick={() => void saveUiPatch({ accentColor: preset.id })}
                    >
                      <span class="accent-dot" style:background-color={preset.swatch}></span>
                      <span class="accent-name">{i18n.t(preset.labelKey)}</span>
                    </button>
                  {/each}
                </div>
              </div>

              <label class="field">
                <span class="field-label">{i18n.t("appearance.uiLanguage")}</span>
                <select
                  value={overlayStore.uiSettings.uiLocale}
                  onchange={(e) =>
                    void saveUiPatch({
                      uiLocale: e.currentTarget.value as UiLocalePreference,
                    })}
                >
                  <option value="system">{i18n.t("appearance.uiLanguage.system")}</option>
                  <option value="zh-CN">{i18n.t("appearance.uiLanguage.zhCN")}</option>
                  <option value="ja">{i18n.t("appearance.uiLanguage.ja")}</option>
                  <option value="en">{i18n.t("appearance.uiLanguage.en")}</option>
                </select>
              </label>

              <label class="field">
                <span class="field-label">{i18n.t("appearance.closeBehavior")}</span>
                <select
                  value={overlayStore.uiSettings.closeBehavior}
                  onchange={(e) =>
                    void saveUiPatch({
                      closeBehavior: e.currentTarget.value as CloseBehavior,
                    })}
                >
                  <option value="hideToTray">
                    {i18n.t("appearance.closeBehavior.hideToTray")}
                  </option>
                  <option value="quit">{i18n.t("appearance.closeBehavior.quit")}</option>
                </select>
              </label>
            </section>

            <section class="card form-stack">
              <h3>{i18n.t("appearance.overlaySection")}</h3>

              <label class="field">
                <span class="field-label">{i18n.t("appearance.layoutMode")}</span>
                <select
                  value={overlayStore.uiSettings.layoutMode}
                  onchange={(e) =>
                    void saveUiPatch({
                      layoutMode: e.currentTarget.value as "singleLine" | "doubleLine",
                    })}
                >
                  <option value="doubleLine">
                    {i18n.t("appearance.layoutMode.doubleLine")}
                  </option>
                  <option value="singleLine">
                    {i18n.t("appearance.layoutMode.singleLine")}
                  </option>
                </select>
              </label>

              <div class="toggle-group">
                <label class="toggle-row">
                  <span>{i18n.t("appearance.showFurigana")}</span>
                  <input
                    type="checkbox"
                    checked={overlayStore.uiSettings.showFurigana}
                    onchange={(e) =>
                      void saveUiPatch({ showFurigana: e.currentTarget.checked })}
                  />
                </label>
                <label class="toggle-row">
                  <span>{i18n.t("appearance.showRomaji")}</span>
                  <input
                    type="checkbox"
                    checked={overlayStore.uiSettings.showRomaji}
                    onchange={(e) =>
                      void saveUiPatch({ showRomaji: e.currentTarget.checked })}
                  />
                </label>
                <label class="toggle-row">
                  <span>{i18n.t("appearance.showTranslation")}</span>
                  <input
                    type="checkbox"
                    checked={overlayStore.uiSettings.showTranslation}
                    onchange={(e) =>
                      void saveUiPatch({ showTranslation: e.currentTarget.checked })}
                  />
                </label>
                <label class="toggle-row">
                  <span>{i18n.t("appearance.autoHideWhenPaused")}</span>
                  <input
                    type="checkbox"
                    checked={overlayStore.uiSettings.autoHideWhenPaused}
                    onchange={(e) =>
                      void saveUiPatch({ autoHideWhenPaused: e.currentTarget.checked })}
                  />
                </label>
              </div>

              <label class="field">
                <span class="field-label tabular">
                  {i18n.t("appearance.fontSize", {
                    size: overlayStore.uiSettings.fontSizePx,
                  })}
                </span>
                <input
                  type="range"
                  min="18"
                  max="48"
                  value={overlayStore.uiSettings.fontSizePx}
                  oninput={(e) =>
                    void saveUiPatch({ fontSizePx: Number(e.currentTarget.value) })}
                />
              </label>

              <label class="field">
                <span class="field-label tabular">
                  {i18n.t("appearance.backgroundOpacity", {
                    percent: Math.round(overlayStore.uiSettings.backgroundOpacity * 100),
                  })}
                </span>
                <input
                  type="range"
                  min="0"
                  max="0.9"
                  step="0.05"
                  value={overlayStore.uiSettings.backgroundOpacity}
                  oninput={(e) =>
                    void saveUiPatch({
                      backgroundOpacity: Number(e.currentTarget.value),
                    })}
                />
              </label>

              <label class="field">
                <span class="field-label">
                  {i18n.t("appearance.unlockHotkey", {
                    hotkey: overlayStore.uiSettings.unlockHotkey,
                  })}
                </span>
                <input
                  type="text"
                  value={overlayStore.uiSettings.unlockHotkey}
                  onchange={(e) =>
                    void saveUiPatch({ unlockHotkey: e.currentTarget.value.trim() })}
                  placeholder="Ctrl+Alt+L"
                />
              </label>
            </section>
          </div>
        </div>
      {:else if activeTab === "network"}
        <div class="settings-scroll la-scroll">
          <div class="settings-column">
            <section class="card form-stack">
              <h3>{i18n.t("network.proxyTitle")}</h3>
              <label class="field">
                <span class="field-label">{i18n.t("network.proxyMode")}</span>
                <select bind:value={proxyMode}>
                  <option value="system">{i18n.t("network.proxyMode.system")}</option>
                  <option value="direct">{i18n.t("network.proxyMode.direct")}</option>
                  <option value="custom">{i18n.t("network.proxyMode.custom")}</option>
                </select>
              </label>

              {#if proxyMode === "custom"}
                <div class="proxy-grid">
                  <select bind:value={proxyScheme}>
                    <option value="http">{i18n.t("network.proxyScheme.http")}</option>
                    <option value="socks5">{i18n.t("network.proxyScheme.socks5")}</option>
                    <option value="https">{i18n.t("network.proxyScheme.https")}</option>
                  </select>
                  <input type="text" bind:value={proxyHost} placeholder="127.0.0.1" />
                  <input type="number" bind:value={proxyPort} min="1" max="65535" />
                </div>
              {/if}

              <div class="action-row">
                <button type="button" class="btn-primary" onclick={() => void saveProxy()}>
                  {i18n.t("network.saveProxy")}
                </button>
                <button type="button" class="btn-secondary" onclick={() => void probeProxy()}>
                  {i18n.t("network.testConnectivity")}
                </button>
                {#if connectivityMsg}
                  <span
                    class={[
                      "probe-msg",
                      {
                        ok: connectivityTone === "ok",
                        err: connectivityTone === "err",
                      },
                    ]}
                  >
                    {connectivityMsg}
                  </span>
                {/if}
              </div>
            </section>

            <section class="card form-stack">
              <div class="card-head-row">
                <h3>{i18n.t("network.lyricsSourcesTitle")}</h3>
                <button
                  type="button"
                  class="btn-secondary"
                  onclick={openAddLyricsProviderForm}
                >
                  {i18n.t("network.lyricsSourcesAddBtn")}
                </button>
              </div>

              <div class="provider-list">
                {#each lyricsProvidersDraft as item, idx (item.id)}
                  <div class="asset-card provider-card">
                    <div class="asset-info">
                      <div class="action-row">
                        <span class="tag-pill accent tabular">#{idx + 1}</span>
                        <strong>{item.displayName}</strong>
                        <span class="tag-pill">
                          {item.kind === "builtInLrclib"
                            ? i18n.t("network.lyricsSourcesBuiltIn")
                            : i18n.t("network.lyricsSourcesCustom")}
                        </span>
                        {#if item.apiKeyMasked}
                          <span class="tag-pill accent">
                            {i18n.t("network.apiKeyStored", { masked: item.apiKeyMasked })}
                          </span>
                        {/if}
                      </div>
                      {#if item.baseUrl}
                        <p class="muted provider-url">{item.baseUrl}</p>
                      {/if}
                      {#if providerProbeStatus[item.id]}
                        <span
                          class={[
                            "probe-msg",
                            {
                              ok: providerProbeStatus[item.id].tone === "ok",
                              err: providerProbeStatus[item.id].tone === "err",
                            },
                          ]}
                        >
                          {providerProbeStatus[item.id].msg}
                        </span>
                      {/if}
                    </div>

                    <div class="asset-actions provider-actions">
                      <label class="provider-enable-toggle">
                        <input type="checkbox" bind:checked={item.enabled} />
                      </label>
                      <button
                        type="button"
                        class="btn-ghost"
                        disabled={idx === 0}
                        title={i18n.t("network.lyricsSourcesMoveUp")}
                        onclick={() => moveLyricsProvider(idx, -1)}
                      >
                        ↑
                      </button>
                      <button
                        type="button"
                        class="btn-ghost"
                        disabled={idx === lyricsProvidersDraft.length - 1}
                        title={i18n.t("network.lyricsSourcesMoveDown")}
                        onclick={() => moveLyricsProvider(idx, 1)}
                      >
                        ↓
                      </button>
                      <button
                        type="button"
                        class="btn-secondary"
                        onclick={() => void probeLyricsProvider(item, idx)}
                      >
                        {i18n.t("network.lyricsSourcesTest")}
                      </button>
                      {#if item.kind === "customHttp"}
                        <button
                          type="button"
                          class="btn-secondary"
                          onclick={() => openEditLyricsProviderForm(item)}
                        >
                          {i18n.t("network.lyricsSourcesEdit")}
                        </button>
                        <button
                          type="button"
                          class="btn-secondary"
                          onclick={() => void deleteCustomLyricsProvider(item.id)}
                        >
                          {i18n.t("common.delete")}
                        </button>
                      {/if}
                    </div>
                  </div>
                {/each}
              </div>

              {#if showProviderForm}
                <div class="provider-editor form-stack">
                  <h4>
                    {editingProviderId
                      ? i18n.t("network.lyricsSourcesFormEditTitle")
                      : i18n.t("network.lyricsSourcesFormAddTitle")}
                  </h4>
                  <label class="field">
                    <span class="field-label">{i18n.t("network.lyricsSourcesName")}</span>
                    <input
                      type="text"
                      bind:value={providerFormName}
                      placeholder={i18n.t("network.lyricsSourcesNamePlaceholder")}
                    />
                  </label>
                  <label class="field">
                    <span class="field-label">{i18n.t("network.lyricsSourcesBaseUrl")}</span>
                    <input
                      type="text"
                      bind:value={providerFormBaseUrl}
                      placeholder={i18n.t("network.lyricsSourcesBaseUrlPlaceholder")}
                    />
                  </label>
                  <label class="field">
                    <span class="field-label">{i18n.t("network.lyricsSourcesAuthHeader")}</span>
                    <input
                      type="text"
                      bind:value={providerFormAuthHeader}
                      placeholder={i18n.t("network.lyricsSourcesAuthHeaderPlaceholder")}
                    />
                  </label>
                  <label class="field">
                    <span class="field-label-row">
                      <span>{i18n.t("network.lyricsSourcesApiKey")}</span>
                      {#if providerFormKeyMasked}
                        <span class="tag-pill accent">
                          {i18n.t("network.apiKeyStored", { masked: providerFormKeyMasked })}
                        </span>
                      {/if}
                    </span>
                    <input
                      type="password"
                      bind:value={providerFormApiKey}
                      placeholder={providerFormHasKey
                        ? i18n.t("network.apiKeyKeepPlaceholder")
                        : i18n.t("network.apiKeyEnterPlaceholder")}
                    />
                  </label>
                  <label class="toggle-row">
                    <span>{i18n.t("network.lyricsSourcesSupportsSearch")}</span>
                    <input type="checkbox" bind:checked={providerFormSupportsSearch} />
                  </label>
                  <div class="action-row">
                    <button
                      type="button"
                      class="btn-primary"
                      onclick={() => void applyLyricsProviderForm()}
                    >
                      {i18n.t("network.lyricsSourcesConfirmBtn")}
                    </button>
                    <button
                      type="button"
                      class="btn-secondary"
                      onclick={() => {
                        showProviderForm = false;
                        editingProviderId = null;
                      }}
                    >
                      {i18n.t("common.cancel")}
                    </button>
                  </div>
                </div>
              {/if}

              <div class="action-row">
                <button
                  type="button"
                  class="btn-primary"
                  onclick={() => void saveLyricsProvidersList()}
                >
                  {i18n.t("network.lyricsSourcesSaveBtn")}
                </button>
              </div>
            </section>

            <section class="card form-stack">
              <h3>{i18n.t("network.annotatorTitle")}</h3>
              <label class="field">
                <span class="field-label">{i18n.t("network.romajiStyle")}</span>
                <select bind:value={romajiStyle}>
                  <option value="hepburn">{i18n.t("network.romajiStyle.hepburn")}</option>
                  <option value="kunrei">{i18n.t("network.romajiStyle.kunrei")}</option>
                </select>
              </label>
              <label class="toggle-row">
                <span>{i18n.t("network.enableLlmRefinement")}</span>
                <input type="checkbox" bind:checked={enableLlmRefinement} />
              </label>
              <div class="action-row">
                <button type="button" class="btn-primary" onclick={() => void saveAnnotator()}>
                  {i18n.t("network.applyAnnotator")}
                </button>
              </div>
            </section>

            <section class="card form-stack">
              <h3>{i18n.t("network.llmTitle")}</h3>
              <label class="field">
                <span class="field-label">{i18n.t("network.llmProtocol")}</span>
                <select bind:value={llmKind}>
                  <option value="openAiCompatible">{i18n.t("network.llmProtocol.openAi")}</option>
                  <option value="geminiNative">{i18n.t("network.llmProtocol.gemini")}</option>
                  <option value="anthropic">{i18n.t("network.llmProtocol.anthropic")}</option>
                </select>
              </label>
              <label class="field">
                <span class="field-label">{i18n.t("network.baseUrl")}</span>
                <input type="text" bind:value={llmBaseUrl} placeholder="https://api.openai.com/v1" />
              </label>
              <label class="field">
                <span class="field-label">{i18n.t("network.model")}</span>
                <input
                  type="text"
                  bind:value={llmModel}
                  placeholder="gpt-4.1-mini / gemini-2.5-flash"
                />
              </label>
              <label class="field">
                <span class="field-label-row">
                  <span>{i18n.t("network.apiKey")}</span>
                  {#if llmKeyMasked}
                    <span class="tag-pill accent">
                      {i18n.t("network.apiKeyStored", { masked: llmKeyMasked })}
                    </span>
                  {/if}
                </span>
                <input
                  type="password"
                  bind:value={llmApiKey}
                  placeholder={llmKeyMasked
                    ? i18n.t("network.apiKeyKeepPlaceholder")
                    : i18n.t("network.apiKeyEnterPlaceholder")}
                />
              </label>
              <div class="action-row">
                <button type="button" class="btn-primary" onclick={() => void saveLlmProfile()}>
                  {i18n.t("network.saveLlm")}
                </button>
                <button
                  type="button"
                  class="btn-secondary"
                  disabled={isProbingLlm}
                  onclick={() => void probeLlm()}
                >
                  {isProbingLlm ? i18n.t("common.working") : i18n.t("network.testLlm")}
                </button>
                {#if llmProbeMsg}
                  <span
                    class={[
                      "probe-msg",
                      {
                        ok: llmProbeTone === "ok",
                        err: llmProbeTone === "err",
                      },
                    ]}
                  >
                    {llmProbeMsg}
                  </span>
                {/if}
              </div>
            </section>

            <section class="card form-stack">
              <h3>{i18n.t("network.translatorTitle")}</h3>
              <label class="field">
                <span class="field-label">{i18n.t("network.translatorProvider")}</span>
                <select bind:value={translatorMode}>
                  <option value="none">{i18n.t("network.translator.none")}</option>
                  <option value="llmBatch">{i18n.t("network.translator.llmBatch")}</option>
                  <option value="azure">{i18n.t("network.translator.azure")}</option>
                  <option value="google">{i18n.t("network.translator.google")}</option>
                  <option value="deepL">{i18n.t("network.translator.deepL")}</option>
                </select>
              </label>
              <label class="field">
                <span class="field-label">{i18n.t("network.targetLang")}</span>
                <input type="text" bind:value={targetLang} placeholder="zh-CN" />
              </label>
              {#if translatorMode === "azure"}
                <label class="field">
                  <span class="field-label">{i18n.t("network.azureRegion")}</span>
                  <input type="text" bind:value={translatorRegion} placeholder="eastasia" />
                </label>
              {/if}
              {#if translatorMode === "azure" || translatorMode === "google" || translatorMode === "deepL"}
                <label class="field">
                  <span class="field-label-row">
                    <span>{i18n.t("network.translatorApiKey")}</span>
                    {#if translatorHasKey}
                      <span class="tag-pill accent">{i18n.t("network.storedInKeychain")}</span>
                    {/if}
                  </span>
                  <input
                    type="password"
                    bind:value={translatorApiKey}
                    placeholder={translatorHasKey
                      ? i18n.t("network.apiKeyKeepPlaceholder")
                      : i18n.t("network.apiKeyEnterPlaceholder")}
                  />
                </label>
              {/if}
              <div class="action-row">
                <button type="button" class="btn-primary" onclick={() => void saveTranslator()}>
                  {i18n.t("network.saveTranslator")}
                </button>
              </div>
            </section>
          </div>
        </div>
      {:else}
        <div class="settings-scroll la-scroll">
          <div class="settings-column">
            <section class="card form-stack">
              <h3>{i18n.t("assets.autoTitle")}</h3>
              <label class="toggle-row">
                <span>{i18n.t("assets.autoLoadToggle")}</span>
                <input
                  type="checkbox"
                  checked={autoLoadOnJapaneseTrack}
                  onchange={(e) =>
                    void saveAnnotator({ autoLoadOnJapaneseTrack: e.currentTarget.checked })}
                />
              </label>
              <label class="field">
                <span class="field-label">{i18n.t("assets.idleUnloadLabel")}</span>
                <select
                  value={idleUnloadSecs}
                  onchange={(e) =>
                    void saveAnnotator({ idleUnloadSecs: Number(e.currentTarget.value) })}
                >
                  <option value={60}>{i18n.t("assets.idleUnload.60")}</option>
                  <option value={300}>{i18n.t("assets.idleUnload.300")}</option>
                  <option value={900}>{i18n.t("assets.idleUnload.900")}</option>
                  <option value={0}>{i18n.t("assets.idleUnload.0")}</option>
                </select>
              </label>
            </section>

            <section class="card form-stack">
              <h3>{i18n.t("assets.dictionariesTitle")}</h3>
              {#each assetsStore.items as asset (asset.id)}
                <div class="asset-card">
                  <div class="asset-info">
                    <div class="action-row">
                      <strong>{i18n.tAssetName(asset)}</strong>
                      {#if preferredDictionaryId === asset.id || (!preferredDictionaryId && asset.id === "ja-ipadic-v1" && (asset.state.status === "installed" || asset.state.status === "loaded"))}
                        <span class="tag-pill accent">{i18n.t("common.default")}</span>
                      {/if}
                    </div>
                    <p class="muted">{i18n.tAssetDescription(asset)}</p>
                    <div class="action-row">
                      <span
                        class={[
                          "tag-pill",
                          {
                            success: asset.state.status === "loaded",
                            danger: asset.state.status === "failed",
                          },
                        ]}
                      >
                        {#if asset.state.status === "loaded"}
                          {i18n.t("assets.status.loaded")}
                        {:else if asset.state.status === "installed"}
                          {i18n.t("assets.status.installed")}
                        {:else if asset.state.status === "loading"}
                          {i18n.t("assets.status.loading")}
                        {:else if asset.state.status === "verifying"}
                          {i18n.t("assets.status.verifying")}
                        {:else if asset.state.status === "downloading"}
                          {i18n.t("assets.status.downloading")}
                        {:else if asset.state.status === "failed"}
                          {i18n.t("assets.status.failed", { reason: asset.state.reason })}
                        {:else}
                          {i18n.t("assets.status.notInstalled")}
                        {/if}
                      </span>
                    </div>
                    {#if assetsStore.progressById[asset.id]}
                      <p class="muted tabular">
                        {i18n.t("assets.downloadProgress", {
                          downloaded: formatBytes(
                            assetsStore.progressById[asset.id].downloadedBytes,
                          ),
                          total: assetsStore.progressById[asset.id].totalBytes
                            ? ` / ${formatBytes(assetsStore.progressById[asset.id].totalBytes!)}`
                            : "",
                          speed: formatBytes(assetsStore.progressById[asset.id].speedBps),
                        })}
                      </p>
                    {/if}
                  </div>
                  <div class="asset-actions">
                    {#if asset.state.status === "notInstalled" || asset.state.status === "failed"}
                      <button
                        type="button"
                        class="btn-primary"
                        onclick={() =>
                          void runAssetAction(
                            i18n.t("banner.actionDownload", { name: i18n.tAssetName(asset) }),
                            () => bridge.downloadAsset(asset.id),
                          )}
                      >
                        {i18n.t("assets.downloadBtn", {
                          size: formatBytes(asset.expectedBytes),
                        })}
                      </button>
                    {:else if asset.state.status === "downloading"}
                      <button
                        type="button"
                        class="btn-secondary"
                        onclick={() =>
                          void runAssetAction(
                            i18n.t("banner.actionCancelDownload", {
                              name: i18n.tAssetName(asset),
                            }),
                            () => bridge.cancelAssetDownload(asset.id),
                          )}
                      >
                        {i18n.t("common.cancel")}
                      </button>
                    {:else if asset.state.status === "verifying" || asset.state.status === "loading"}
                      <span class="muted">{i18n.t("common.working")}</span>
                    {:else if asset.state.status === "installed" || asset.state.status === "loaded"}
                      {#if preferredDictionaryId !== asset.id}
                        <button
                          type="button"
                          class="btn-primary"
                          onclick={() =>
                            void runAssetAction(
                              i18n.t("banner.actionSetDefault", {
                                name: i18n.tAssetName(asset),
                              }),
                              () => saveAnnotator({ preferredDictionaryId: asset.id }),
                            )}
                        >
                          {i18n.t("assets.setDefaultBtn")}
                        </button>
                      {/if}
                      <button
                        type="button"
                        class="btn-secondary"
                        onclick={() =>
                          void runAssetAction(
                            i18n.t("banner.actionUninstall", { name: i18n.tAssetName(asset) }),
                            () => bridge.uninstallAsset(asset.id),
                          )}
                      >
                        {i18n.t("assets.uninstallBtn")}
                      </button>
                    {/if}
                  </div>
                </div>
              {/each}

              <details class="advanced-box">
                <summary class="muted">{i18n.t("assets.advancedSummary")}</summary>
                <div class="action-row" style:margin-top="0.75rem">
                  {#each assetsStore.items as asset (asset.id)}
                    {#if asset.state.status === "installed"}
                      <button
                        type="button"
                        class="btn-secondary"
                        onclick={() =>
                          void runAssetAction(
                            i18n.t("banner.actionLoad", { name: i18n.tAssetName(asset) }),
                            () => bridge.loadAsset(asset.id),
                          )}
                      >
                        {i18n.t("assets.preloadBtn", { id: asset.id })}
                      </button>
                    {:else if asset.state.status === "loaded"}
                      <button
                        type="button"
                        class="btn-secondary"
                        onclick={() =>
                          void runAssetAction(
                            i18n.t("banner.actionRelease", { name: i18n.tAssetName(asset) }),
                            () => bridge.unloadAsset(asset.id),
                          )}
                      >
                        {i18n.t("assets.releaseBtn", { id: asset.id })}
                      </button>
                    {/if}
                  {/each}
                </div>
              </details>
            </section>

            <section class="card form-stack">
              <h3>{i18n.t("assets.storageTitle")}</h3>
              <div class="stats-grid">
                <div class="stat-box">
                  <span class="muted">{i18n.t("assets.storageCache")}</span>
                  <strong class="tabular">
                    {formatBytes(assetsStore.storageStats.cacheBytes)}
                  </strong>
                </div>
                <div class="stat-box">
                  <span class="muted">{i18n.t("assets.storageUserdata")}</span>
                  <strong class="tabular">
                    {formatBytes(assetsStore.storageStats.userdataBytes)}
                  </strong>
                </div>
                <div class="stat-box">
                  <span class="muted">{i18n.t("assets.storageAssets")}</span>
                  <strong class="tabular">
                    {formatBytes(assetsStore.storageStats.assetsBytes)}
                  </strong>
                </div>
              </div>
              <div class="action-row">
                <button
                  type="button"
                  class="btn-secondary"
                  onclick={() => void handleClearCache("all")}
                >
                  {i18n.t("assets.clearCacheBtn")}
                </button>
              </div>
            </section>

            <section class="card form-stack">
              <div class="card-head-row">
                <h3>{i18n.t("assets.manualLyricsTitle")}</h3>
                <button
                  type="button"
                  class="btn-secondary"
                  onclick={() => (importModalOpen = true)}
                >
                  {i18n.t("lyrics.importBtn")}
                </button>
              </div>
              {#if manualLyricsList.length === 0}
                <p class="muted">{i18n.t("assets.manualLyricsEmpty")}</p>
              {:else}
                <div class="manual-lyrics-list">
                  {#each manualLyricsList as item (item.trackFingerprint)}
                    <div class="asset-card">
                      <div class="asset-info">
                        <strong>
                          {item.title
                            ? item.artist
                              ? `${item.title} — ${item.artist}`
                              : item.title
                            : i18n.t("assets.manualLyricsUnknownTrack", {
                                fp: item.trackFingerprint.slice(0, 10),
                              })}
                        </strong>
                        <div class="action-row">
                          <span class={["tag-pill", { accent: item.isSynced }]}>
                            {item.isSynced ? i18n.t("common.synced") : i18n.t("common.plain")}
                          </span>
                          <span class="tag-pill">
                            {i18n.t("assets.manualLyricsLineCount", { count: item.lineCount })}
                          </span>
                        </div>
                      </div>
                      <div class="asset-actions">
                        <button
                          type="button"
                          class="btn-secondary"
                          onclick={() => void removeManualLyrics(item.trackFingerprint)}
                        >
                          {i18n.t("common.delete")}
                        </button>
                      </div>
                    </div>
                  {/each}
                </div>
              {/if}
            </section>
          </div>
        </div>
      {/if}
    </main>
  </div>

  {#if lineContextMenu}
    <div
      bind:this={contextMenuEl}
      class="line-context-menu"
      role="menu"
      aria-label={i18n.t("lyrics.contextMenuLabel")}
      style:left={`${lineContextMenu.x}px`}
      style:top={`${lineContextMenu.y}px`}
    >
      <button
        type="button"
        role="menuitem"
        class="context-menu-item primary"
        onclick={() => lineContextMenu && openCorrectionModal(lineContextMenu.line, "all")}
      >
        {i18n.t("lyrics.ctxEditAll")}
      </button>
      <div class="context-menu-sep" role="separator"></div>
      <button
        type="button"
        role="menuitem"
        class="context-menu-item"
        onclick={() => lineContextMenu && openCorrectionModal(lineContextMenu.line, "text")}
      >
        {i18n.t("lyrics.ctxEditText")}
      </button>
      <button
        type="button"
        role="menuitem"
        class="context-menu-item"
        onclick={() => lineContextMenu && openCorrectionModal(lineContextMenu.line, "ruby")}
      >
        {i18n.t("lyrics.ctxEditRuby")}
      </button>
      <button
        type="button"
        role="menuitem"
        class="context-menu-item"
        onclick={() => lineContextMenu && openCorrectionModal(lineContextMenu.line, "translation")}
      >
        {i18n.t("lyrics.ctxEditTranslation")}
      </button>
      {#if isLineEdited(lineContextMenu.line.index)}
        <div class="context-menu-sep" role="separator"></div>
        <button
          type="button"
          role="menuitem"
          class="context-menu-item danger"
          onclick={() =>
            lineContextMenu && void quickResetLineFromMenu(lineContextMenu.line.index)}
        >
          {i18n.t("lyrics.ctxResetLine")}
        </button>
      {/if}
    </div>
  {/if}

  <LineCorrectionModal
    open={correctionModalOpen}
    focusSection={correctionFocusSection}
    {bridge}
    track={playbackStore.activeTrack}
    lyricDocId={playbackStore.lyrics?.id ?? ""}
    line={correctionTargetLine}
    annotation={correctionTargetLine
      ? playbackStore.annotationByLine.get(correctionTargetLine.index)
      : undefined}
    translation={correctionTargetLine
      ? (playbackStore.translationByLine.get(correctionTargetLine.index) ?? "")
      : ""}
    {targetLang}
    hasOverrides={correctionTargetLine
      ? isLineEdited(correctionTargetLine.index)
      : false}
    onClose={() => (correctionModalOpen = false)}
    onSaved={handleLineCorrectionSaved}
    onReset={handleLineCorrectionReset}
    onError={(msg) => pushToast(msg, "error")}
  />

  <ManualLyricsImportModal
    open={importModalOpen}
    {bridge}
    activeTrack={playbackStore.activeTrack}
    onClose={() => (importModalOpen = false)}
    onImported={handleManualLyricsImported}
    onError={(msg) => pushToast(msg, "error")}
  />

  <ToastHost
    items={toasts}
    onDismiss={dismissToast}
    onPauseChange={(paused) => (toastPaused = paused)}
  />
</div>

<style>
  /* Fixed-viewport Desktop App Shell: never scrolls the whole window */
  .app-shell {
    height: 100dvh;
    width: 100%;
    overflow: hidden;
    display: grid;
    grid-template-columns: var(--sidebar-width) minmax(0, 1fr);
    background: var(--surface-canvas);
    color: var(--text-primary);
    transition: grid-template-columns var(--dur-medium) var(--ease-standard);
  }

  .app-shell.sidebar-collapsed {
    grid-template-columns: var(--sidebar-collapsed-width) minmax(0, 1fr);
  }

  .app-shell.sidebar-collapsed .sidebar {
    padding: var(--space-3) var(--space-2);
    align-items: center;
  }

  .app-shell.sidebar-collapsed .brand {
    justify-content: center;
    padding: var(--space-1);
  }

  .app-shell.sidebar-collapsed .brand-copy,
  .app-shell.sidebar-collapsed .nav-label {
    display: none;
  }

  .app-shell.sidebar-collapsed .nav-item,
  .app-shell.sidebar-collapsed .dock-btn {
    justify-content: center;
    padding: 0.62rem;
  }

  /* Fixed Sidebar */
  .sidebar {
    height: 100%;
    min-height: 0;
    background: var(--surface-sidebar);
    border-right: 1px solid var(--border-hairline);
    padding: var(--space-4) var(--space-3);
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    user-select: none;
    overflow: hidden;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-1) var(--space-2);
  }

  .brand-mark {
    width: 34px;
    height: 34px;
    border-radius: 10px;
    background: linear-gradient(
      135deg,
      var(--accent),
      color-mix(in srgb, var(--accent) 68%, var(--la-accent-gradient-end, #38bdf8))
    );
    color: var(--accent-fg, #ffffff);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    box-shadow: 0 4px 12px color-mix(in srgb, var(--accent) 32%, transparent);
  }

  .brand-copy {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .brand-copy h1 {
    margin: 0;
    font-size: 0.96rem;
    font-weight: 700;
    letter-spacing: -0.01em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .nav-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .nav-item {
    position: relative;
    width: 100%;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0.58rem 0.72rem;
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-secondary);
    font-size: 0.875rem;
    font-weight: 500;
    text-align: left;
    cursor: pointer;
    transition:
      background-color var(--dur-fast) var(--ease-standard),
      color var(--dur-fast) var(--ease-standard),
      border-color var(--dur-fast) var(--ease-standard);
  }

  .nav-item:hover {
    background: var(--surface-hover);
    color: var(--text-primary);
  }

  .nav-item.active {
    background: var(--accent-soft);
    border-color: var(--accent-border);
    color: var(--accent);
    font-weight: 600;
  }

  .nav-icon {
    flex-shrink: 0;
  }

  .nav-label {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .sidebar-footer {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding-top: var(--space-2);
    border-top: 1px solid var(--border-hairline);
  }

  .sidebar-divider {
    height: 1px;
    background: var(--border-hairline);
    margin: var(--space-1) var(--space-2);
  }

  .dock-btn {
    width: 100%;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0.52rem 0.72rem;
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-secondary);
    font-size: 0.83rem;
    font-weight: 500;
    cursor: pointer;
    transition:
      background-color var(--dur-fast) var(--ease-standard),
      color var(--dur-fast) var(--ease-standard),
      border-color var(--dur-fast) var(--ease-standard);
  }

  .dock-btn:hover {
    background: var(--surface-hover);
    color: var(--text-primary);
  }

  .dock-btn.active {
    background: var(--accent-soft);
    color: var(--accent);
    border-color: var(--accent-border);
  }

  .dock-btn.danger {
    color: var(--danger);
  }

  .dock-btn.danger:hover {
    background: var(--danger-soft);
    border-color: color-mix(in srgb, var(--danger) 30%, transparent);
  }

  /* Right Workspace Column */
  .workspace-col {
    height: 100%;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .topbar {
    height: var(--header-height);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
    padding: 0 var(--space-4);
    border-bottom: 1px solid var(--border-hairline);
    background: var(--surface-card);
  }

  .topbar-title-group {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }

  .sidebar-toggle-btn {
    width: 30px;
    height: 30px;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-secondary);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
    transition:
      background-color var(--dur-fast) var(--ease-standard),
      color var(--dur-fast) var(--ease-standard);
  }

  .sidebar-toggle-btn:hover {
    background: var(--surface-hover);
    color: var(--text-primary);
  }

  .page-title {
    margin: 0;
    font-size: 0.98rem;
    font-weight: 650;
    letter-spacing: -0.01em;
    white-space: nowrap;
  }

  .now-playing-pill {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    max-width: 60%;
    padding: 0.3rem 0.75rem;
    border-radius: var(--radius-pill);
    background: var(--surface-subtle);
    border: 1px solid var(--border-hairline);
    font-size: 0.8rem;
  }

  .status-dot {
    width: 7px;
    height: 7px;
    border-radius: var(--radius-pill);
    background: var(--text-tertiary);
    flex-shrink: 0;
  }

  .status-dot.playing {
    background: var(--success);
    box-shadow: 0 0 8px color-mix(in srgb, var(--success) 65%, transparent);
  }

  .np-text {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .np-sep {
    margin: 0 0.25rem;
    color: var(--text-tertiary);
  }

  .np-artist,
  .np-idle {
    color: var(--text-secondary);
  }

  .workspace-body {
    flex: 1;
    min-height: 0;
    overflow: hidden;
    container-name: workspace;
    container-type: inline-size;
  }

  /* Lyrics + AI Explainer Dual-Pane Split */
  .split-view {
    height: 100%;
    padding: var(--space-4);
    display: grid;
    grid-template-columns: minmax(0, 1.15fr) minmax(0, 0.85fr);
    gap: var(--space-4);
  }

  .pane {
    min-width: 0;
    min-height: 0;
    background: var(--surface-card);
    border: 1px solid var(--border-hairline);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-card);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .pane-head {
    flex-shrink: 0;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-4);
    border-bottom: 1px solid var(--border-hairline);
    flex-wrap: wrap;
  }

  .pane-head h3 {
    margin: 0;
    font-size: 0.96rem;
    font-weight: 650;
  }

  .track-meta {
    min-width: 0;
    flex: 1;
  }

  .track-title-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }

  .track-meta h3,
  .track-meta p {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .pane-actions {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    flex-shrink: 0;
  }

  .pill-segment {
    display: inline-flex;
    align-items: center;
    background: var(--surface-subtle);
    border: 1px solid var(--border-hairline);
    border-radius: var(--radius-pill);
    padding: 2px;
  }

  .pill-seg-btn {
    border: 0;
    background: transparent;
    color: var(--text-primary);
    border-radius: var(--radius-pill);
    padding: 0.24rem 0.55rem;
    font-size: 0.76rem;
    font-weight: 600;
    cursor: pointer;
    transition: background-color var(--dur-fast) var(--ease-standard);
  }

  .pill-seg-btn:hover {
    background: var(--surface-hover);
  }

  .pill-seg-value {
    font-size: 0.76rem;
    font-variant-numeric: tabular-nums;
    color: var(--text-secondary);
    padding: 0 0.35rem;
  }

  .search-anchor {
    position: relative;
    flex-shrink: 0;
    z-index: 20;
  }

  .lyrics-pane-head {
    flex-wrap: nowrap;
    padding: var(--space-2) var(--space-4);
  }

  .search-bar {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: var(--space-2) var(--space-4);
    border-bottom: 1px solid var(--border-hairline);
  }

  .search-bar input {
    flex: 1;
    min-width: 0;
    min-height: 32px;
    padding: 0.34rem 0.62rem;
    font-size: 0.82rem;
  }

  .compact-btn {
    padding: 0.34rem 0.66rem;
    font-size: 0.78rem;
    white-space: nowrap;
    flex-shrink: 0;
  }

  .candidate-popover {
    position: absolute;
    top: calc(100% + 6px);
    left: var(--space-5);
    right: var(--space-5);
    z-index: 30;
    background: var(--surface-elevated);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-float);
    overflow: hidden;
    display: flex;
    flex-direction: column;
    animation: la-popover-in var(--dur-fast) var(--ease-standard);
  }

  .candidate-popover-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.35rem 0.65rem 0.3rem 0.8rem;
    border-bottom: 1px solid var(--border-hairline);
    background: var(--surface-subtle);
  }

  .popover-close-btn {
    border: 0;
    background: transparent;
    color: var(--text-secondary);
    width: 24px;
    height: 24px;
    border-radius: var(--radius-pill);
    display: grid;
    place-items: center;
    font-size: 1rem;
    line-height: 1;
    cursor: pointer;
    transition:
      background-color var(--dur-fast) var(--ease-standard),
      color var(--dur-fast) var(--ease-standard);
  }

  .popover-close-btn:hover {
    background: var(--surface-hover);
    color: var(--text-primary);
  }

  .candidate-popover-list {
    max-height: min(240px, 46dvh);
    overflow-y: auto;
    padding: var(--space-2);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .candidate-row {
    width: 100%;
    text-align: left;
    border: 1px solid var(--border-hairline);
    background: var(--surface-card);
    color: var(--text-primary);
    border-radius: var(--radius-sm);
    padding: 0.5rem 0.7rem;
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 2px;
    transition:
      border-color var(--dur-fast) var(--ease-standard),
      background-color var(--dur-fast) var(--ease-standard);
  }

  .candidate-row:hover {
    border-color: var(--accent-border);
    background: var(--surface-subtle);
  }

  @keyframes la-popover-in {
    from {
      opacity: 0;
      transform: translateY(-4px) scale(0.985);
    }
    to {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .candidate-popover {
      animation: none;
    }
  }

  .lyric-scroll-wrap {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .pane-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: var(--space-3) var(--space-4);
  }

  .floating-follow-pill {
    position: absolute;
    bottom: var(--space-4);
    left: 50%;
    transform: translateX(-50%);
    border: 1px solid var(--accent-border);
    background: var(--surface-elevated);
    color: var(--accent);
    border-radius: var(--radius-pill);
    padding: 0.38rem 0.9rem;
    font-size: 0.78rem;
    font-weight: 600;
    box-shadow: var(--shadow-float);
    cursor: pointer;
    transition:
      transform var(--dur-fast) var(--ease-standard),
      background-color var(--dur-fast) var(--ease-standard);
  }

  .floating-follow-pill:hover {
    background: var(--accent-soft);
    transform: translateX(-50%) translateY(-1px);
  }

  .lyric-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .lyric-item {
    position: relative;
    display: flex;
    align-items: stretch;
  }

  .lyric-row {
    width: 100%;
    text-align: left;
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-primary);
    border-radius: var(--radius-sm);
    padding: 0.62rem 2.3rem 0.62rem 0.8rem;
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 3px;
    transition:
      background-color var(--dur-fast) var(--ease-standard),
      border-color var(--dur-fast) var(--ease-standard);
  }

  .lyric-row:hover {
    background: var(--surface-hover);
  }

  .lyric-row.current {
    border-color: var(--accent-border);
    background: var(--accent-soft);
  }

  .lyric-main-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .lyric-main {
    font-size: 0.92rem;
    font-weight: 600;
    line-height: 1.45;
  }

  .edited-pill {
    font-size: 0.66rem;
    padding: 0.08rem 0.44rem;
    line-height: 1.25;
  }

  .lyric-more-btn {
    position: absolute;
    top: 50%;
    right: 6px;
    transform: translateY(-50%);
    width: 26px;
    height: 26px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: var(--text-tertiary);
    font-size: 1rem;
    line-height: 1;
    cursor: pointer;
    opacity: 0;
    transition:
      opacity var(--dur-fast) var(--ease-standard),
      background-color var(--dur-fast) var(--ease-standard),
      color var(--dur-fast) var(--ease-standard);
  }

  .lyric-item:hover .lyric-more-btn,
  .lyric-item:focus-within .lyric-more-btn {
    opacity: 1;
  }

  .lyric-more-btn:hover {
    background: var(--surface-elevated);
    border-color: var(--border-subtle);
    color: var(--text-primary);
  }

  .line-context-menu {
    position: fixed;
    z-index: 60;
    min-width: 214px;
    padding: 5px;
    border-radius: var(--radius-md);
    border: 1px solid var(--border-strong);
    background: var(--surface-elevated);
    box-shadow: var(--shadow-float);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .context-menu-item {
    width: 100%;
    text-align: left;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-primary);
    padding: 0.46rem 0.68rem;
    font: inherit;
    font-size: 0.82rem;
    font-weight: 500;
    cursor: pointer;
    transition: background-color var(--dur-fast) var(--ease-standard);
  }

  .context-menu-item:hover {
    background: var(--surface-hover);
  }

  .context-menu-item.primary {
    font-weight: 600;
    color: var(--accent);
  }

  .context-menu-item.danger {
    color: var(--danger);
  }

  .context-menu-item.danger:hover {
    background: var(--danger-soft);
  }

  .context-menu-sep {
    height: 1px;
    margin: 3px 4px;
    background: var(--border-hairline);
  }

  .lyric-sub {
    font-size: 0.82rem;
    color: var(--text-secondary);
  }

  .lyric-row.selected {
    border-color: var(--accent-border);
    box-shadow: inset 3px 0 0 var(--accent);
  }

  /* AI Explainer Content */
  .explain-stack {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .explain-target-quote {
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
    background: var(--surface-subtle);
    border-left: 3px solid var(--accent);
  }

  .explain-target-quote p {
    margin: 4px 0 0;
    font-size: 0.92rem;
    font-weight: 600;
    line-height: 1.45;
  }

  .thinking-card {
    padding: var(--space-4);
    border-radius: var(--radius-md);
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--accent) 8%, var(--surface-subtle)),
      var(--surface-subtle)
    );
    border: 1px solid var(--accent-border);
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .thinking-header {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }

  .thinking-orb {
    width: 36px;
    height: 36px;
    border-radius: 999px;
    flex-shrink: 0;
    display: grid;
    place-items: center;
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 16%, transparent);
    box-shadow: 0 0 0 0 color-mix(in srgb, var(--accent) 35%, transparent);
    animation: la-orb-breathe 2.2s ease-in-out infinite;
  }

  .thinking-sparkle {
    animation: la-sparkle-spin 3.2s cubic-bezier(0.4, 0, 0.2, 1) infinite;
  }

  .thinking-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .thinking-title {
    font-size: 0.9rem;
    font-weight: 600;
  }

  .shimmer-stack {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .shimmer-line {
    height: 11px;
    border-radius: 999px;
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--text-tertiary) 14%, transparent) 0%,
      color-mix(in srgb, var(--accent) 26%, transparent) 50%,
      color-mix(in srgb, var(--text-tertiary) 14%, transparent) 100%
    );
    background-size: 220% 100%;
    animation: la-shimmer 1.6s ease-in-out infinite;
  }

  .shimmer-line.w-100 {
    width: 100%;
  }

  .shimmer-line.w-85 {
    width: 85%;
  }

  .shimmer-line.w-65 {
    width: 65%;
  }

  @keyframes la-orb-breathe {
    0%,
    100% {
      transform: scale(1);
      box-shadow: 0 0 0 0 color-mix(in srgb, var(--accent) 30%, transparent);
    }
    50% {
      transform: scale(1.06);
      box-shadow: 0 0 0 8px transparent;
    }
  }

  @keyframes la-sparkle-spin {
    0% {
      transform: rotate(0deg) scale(0.92);
      opacity: 0.85;
    }
    50% {
      transform: rotate(180deg) scale(1.08);
      opacity: 1;
    }
    100% {
      transform: rotate(360deg) scale(0.92);
      opacity: 0.85;
    }
  }

  @keyframes la-shimmer {
    0% {
      background-position: 200% 0;
    }
    100% {
      background-position: -200% 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .thinking-orb,
    .thinking-sparkle,
    .shimmer-line {
      animation: none;
    }
  }

  .explain-block {
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius-sm);
    background: var(--surface-subtle);
    border: 1px solid var(--border-hairline);
  }

  .explain-block.accent {
    background: var(--accent-soft);
    border-color: var(--accent-border);
  }

  .explain-block p {
    margin: var(--space-1) 0 0;
    font-size: 0.9rem;
    line-height: 1.55;
  }

  .section-kicker {
    font-size: 0.72rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--text-tertiary);
  }

  .explain-section h4 {
    margin: 0 0 var(--space-2);
    font-size: 0.86rem;
    font-weight: 650;
  }

  .detail-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .detail-list li {
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-hairline);
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 0.86rem;
  }

  .vocab-head {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-wrap: wrap;
  }

  .stream-box {
    white-space: pre-wrap;
    font-family: inherit;
    font-size: 0.88rem;
    line-height: 1.6;
    margin: 0;
  }

  .empty-state {
    height: 100%;
    min-height: 160px;
    display: flex;
    align-items: center;
    justify-content: center;
    text-align: center;
    padding: var(--space-6);
  }

  /* Settings Tabs Scroll Container */
  .settings-scroll {
    height: 100%;
    overflow-y: auto;
    padding: var(--space-5);
  }

  .settings-column {
    max-width: 760px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    padding-bottom: var(--space-8);
  }

  .card {
    background: var(--surface-card);
    border: 1px solid var(--border-hairline);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-card);
    padding: var(--space-5);
  }

  .card h3 {
    margin: 0;
    font-size: 0.98rem;
    font-weight: 650;
    letter-spacing: -0.01em;
  }

  .form-stack {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .field-label,
  .field-label-row {
    font-size: 0.85rem;
    font-weight: 550;
    color: var(--text-primary);
  }

  .field-label-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-wrap: wrap;
  }

  .segmented-control {
    display: inline-grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 4px;
    padding: 4px;
    border-radius: var(--radius-sm);
    background: var(--surface-subtle);
    border: 1px solid var(--border-hairline);
    max-width: 380px;
  }

  .segment-option {
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-secondary);
    border-radius: 6px;
    padding: 0.42rem 0.7rem;
    font-size: 0.83rem;
    font-weight: 550;
    cursor: pointer;
    transition:
      background-color var(--dur-fast) var(--ease-standard),
      color var(--dur-fast) var(--ease-standard),
      border-color var(--dur-fast) var(--ease-standard);
  }

  .segment-option:hover {
    color: var(--text-primary);
  }

  .segment-option.active {
    background: var(--surface-elevated);
    color: var(--accent);
    border-color: var(--accent-border);
    box-shadow: 0 1px 3px rgba(15, 23, 42, 0.08);
  }

  .accent-swatch-row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .accent-swatch-btn {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 0.36rem 0.68rem;
    border-radius: var(--radius-pill);
    border: 1px solid var(--border-hairline);
    background: var(--surface-subtle);
    color: var(--text-secondary);
    font-size: 0.8rem;
    font-weight: 550;
    cursor: pointer;
    transition:
      border-color var(--dur-fast) var(--ease-standard),
      background-color var(--dur-fast) var(--ease-standard),
      color var(--dur-fast) var(--ease-standard);
  }

  .accent-swatch-btn:hover {
    background: var(--surface-hover);
    color: var(--text-primary);
  }

  .accent-swatch-btn.active {
    background: var(--accent-soft);
    border-color: var(--accent-border);
    color: var(--accent);
    font-weight: 600;
  }

  .accent-dot {
    width: 12px;
    height: 12px;
    border-radius: 999px;
    flex-shrink: 0;
    box-shadow: inset 0 0 0 1px rgba(0, 0, 0, 0.14);
  }

  .accent-name {
    white-space: nowrap;
  }

  .toggle-group {
    display: flex;
    flex-direction: column;
    border: 1px solid var(--border-hairline);
    border-radius: var(--radius-sm);
    overflow: hidden;
  }

  .toggle-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
    padding: 0.65rem 0.85rem;
    font-size: 0.875rem;
    cursor: pointer;
    background: var(--surface-subtle);
    transition: background-color var(--dur-fast) var(--ease-standard);
  }

  .toggle-group .toggle-row + .toggle-row {
    border-top: 1px solid var(--border-hairline);
  }

  .toggle-row:hover {
    background: var(--surface-hover);
  }

  .proxy-grid {
    display: grid;
    grid-template-columns: minmax(0, 1.4fr) minmax(0, 1fr) 104px;
    gap: var(--space-2);
  }

  .action-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-wrap: wrap;
  }

  /* Buttons */
  .btn-primary,
  .btn-secondary,
  .btn-ghost {
    border-radius: var(--radius-sm);
    padding: 0.48rem 0.9rem;
    font-size: 0.84rem;
    font-weight: 600;
    cursor: pointer;
    transition:
      background-color var(--dur-fast) var(--ease-standard),
      border-color var(--dur-fast) var(--ease-standard),
      transform var(--dur-fast) var(--ease-standard);
  }

  .btn-primary {
    border: 1px solid transparent;
    background: var(--accent);
    color: var(--accent-fg, #ffffff);
  }

  .btn-primary:hover {
    background: var(--accent-hover);
  }

  .btn-secondary {
    border: 1px solid var(--border-strong);
    background: var(--surface-subtle);
    color: var(--text-primary);
  }

  .btn-secondary:hover {
    background: var(--surface-hover);
    border-color: var(--accent-border);
  }

  .btn-ghost {
    border: 1px solid var(--border-hairline);
    background: transparent;
    color: var(--text-secondary);
    padding: 0.36rem 0.7rem;
    font-size: 0.78rem;
  }

  .btn-ghost:hover {
    background: var(--surface-hover);
    color: var(--text-primary);
  }

  .tag-pill {
    display: inline-flex;
    align-items: center;
    font-size: 0.72rem;
    font-weight: 600;
    padding: 0.16rem 0.52rem;
    border-radius: var(--radius-pill);
    border: 1px solid var(--border-hairline);
    background: var(--surface-subtle);
    color: var(--text-secondary);
  }

  .tag-pill.accent {
    background: var(--accent-soft);
    border-color: var(--accent-border);
    color: var(--accent);
  }

  .tag-pill.success {
    background: var(--success-soft);
    border-color: color-mix(in srgb, var(--success) 35%, transparent);
    color: var(--success);
  }

  .tag-pill.danger {
    background: var(--danger-soft);
    border-color: color-mix(in srgb, var(--danger) 35%, transparent);
    color: var(--danger);
  }

  .probe-msg {
    font-size: 0.82rem;
    color: var(--text-secondary);
  }

  .probe-msg.ok {
    color: var(--success);
    font-weight: 550;
  }

  .probe-msg.err {
    color: var(--danger);
  }

  /* Assets & Storage */
  .asset-card {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: var(--space-4);
    padding: var(--space-4);
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-hairline);
    background: var(--surface-subtle);
    flex-wrap: wrap;
  }

  .asset-info {
    flex: 1;
    min-width: 220px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .asset-actions {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-wrap: wrap;
  }

  .advanced-box {
    border: 1px dashed var(--border-strong);
    border-radius: var(--radius-sm);
    padding: var(--space-3) var(--space-4);
  }

  .advanced-box summary {
    cursor: pointer;
    font-weight: 550;
  }

  .stats-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--space-3);
  }

  .card-head-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
  }

  .manual-lyrics-list,
  .provider-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .provider-url {
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    font-size: 0.78rem;
    word-break: break-all;
  }

  .provider-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .provider-enable-toggle {
    display: inline-flex;
    align-items: center;
    cursor: pointer;
    padding: 0 4px;
  }

  .provider-editor {
    padding: var(--space-3);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-md);
    background: var(--surface-subtle);
  }

  .provider-editor h4 {
    margin: 0;
    font-size: 0.9rem;
    font-weight: 700;
  }

  .stat-box {
    border: 1px solid var(--border-hairline);
    background: var(--surface-subtle);
    border-radius: var(--radius-sm);
    padding: var(--space-3) var(--space-4);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .stat-box strong {
    font-size: 1.05rem;
  }

  .alert-error {
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius-sm);
    background: var(--danger-soft);
    border: 1px solid color-mix(in srgb, var(--danger) 35%, transparent);
    color: var(--danger);
    font-size: 0.86rem;
  }

  .muted {
    color: var(--text-secondary);
    margin: 0;
    font-size: 0.84rem;
    line-height: 1.5;
  }

  .tabular {
    font-variant-numeric: tabular-nums;
  }

  /* Responsive Container Queries: stack split panes & compact grids cleanly */
  @container workspace (max-width: 780px) {
    .split-view {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: minmax(0, 1.15fr) minmax(0, 0.85fr);
    }

    .proxy-grid {
      grid-template-columns: minmax(0, 1fr);
    }

    .stats-grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  /* Responsive Viewport Collapse: compact sidebar into 68px Icon Rail on narrow windows */
  @media (max-width: 760px) {
    .app-shell {
      grid-template-columns: 68px minmax(0, 1fr);
    }

    .sidebar {
      padding: var(--space-3) var(--space-2);
      align-items: center;
    }

    .brand {
      justify-content: center;
      padding: var(--space-1);
    }

    .brand-copy,
    .nav-label,
    .sidebar-toggle-btn {
      display: none;
    }

    .nav-item,
    .dock-btn {
      justify-content: center;
      padding: 0.62rem;
    }

    .topbar {
      padding: 0 var(--space-3);
    }

    .now-playing-pill {
      max-width: 55%;
    }
  }
</style>
