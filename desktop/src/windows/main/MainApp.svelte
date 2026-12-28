<script lang="ts">
  import { getDesktopBridge } from "../../bridge/client";
  import { i18n } from "../../i18n/index.svelte";
  import { assetsStore } from "../../state/assets.svelte";
  import { explainerStore } from "../../state/explainer.svelte";
  import { overlayStore } from "../../state/overlay.svelte";
  import { playbackStore } from "../../state/playback.svelte";
  import type {
    CacheScope,
    CoreError,
    LlmKind,
    LyricLine,
    LyricsSearchCandidate,
    ProxyConfig,
    RomajiStyle,
    TranslatorConfig,
  } from "../../types/core";
  import type {
    CloseBehavior,
    CoreSettingsView,
    DesktopUiSettings,
    UiLocalePreference,
  } from "../../types/desktop";

  type TabId = "lyrics" | "appearance" | "network" | "assets";
  type TranslatorMode = "none" | "llmBatch" | "azure" | "google" | "deepL";

  const bridge = getDesktopBridge();

  let activeTab = $state<TabId>("lyrics");
  let coreSettings = $state<CoreSettingsView | null>(null);
  let connectivityMsg = $state<string>("");
  let statusBanner = $state<string>("");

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

  // LLM Profile form state (secrets stored in Windows Credential Manager)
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

  // Manual search state
  let searchKeyword = $state<string>("");
  let searchCandidates = $state<LyricsSearchCandidate[]>([]);
  let isSearching = $state<boolean>(false);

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

      const [bootstrap, settingsView, assetList, stats] = await Promise.all([
        bridge.getBootstrapState(),
        bridge.getCoreSettingsView(),
        bridge.listAssets(),
        bridge.getStorageStats(),
      ]);

      if (!active) return;

      overlayStore.hydrate(bootstrap);
      playbackStore.hydrate(bootstrap);
      assetsStore.setAssets(assetList);
      assetsStore.setStorageStats(stats);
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
    const lines = playbackStore.lyrics.lines;
    const pos = lines.findIndex((item) => item.index === line.index);
    const prevLines = lines.slice(Math.max(0, pos - 2), pos).map((l) => l.text);
    const nextLines = lines.slice(pos + 1, pos + 3).map((l) => l.text);
    const requestId = `req-${Date.now()}-${line.index}`;

    explainerStore.startRequest(requestId, line.text);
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
      explainerStore.fail(err as CoreError);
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
      statusBanner = i18n.t("banner.manualSearchFailed", { error: i18n.tError(err) });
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
      statusBanner = i18n.t("banner.selectedLyrics", {
        title: candidate.title,
        artist: candidate.artist,
      });
    } catch (err) {
      statusBanner = i18n.t("banner.bindLyricsFailed", { error: i18n.tError(err) });
    }
  }

  async function saveUiPatch(patch: Partial<DesktopUiSettings>): Promise<void> {
    const next: DesktopUiSettings = { ...overlayStore.uiSettings, ...patch };
    if (patch.uiLocale) {
      i18n.setPreference(patch.uiLocale);
    }
    await bridge.updateUiSettings(next);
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
      statusBanner = i18n.t("banner.proxySaved");
      return true;
    } catch (err) {
      connectivityMsg = i18n.t("network.invalidProxy", { error: i18n.tError(err) });
      return false;
    }
  }

  async function probeProxy(): Promise<void> {
    connectivityMsg = i18n.t("network.testingProxy");
    const saved = await saveProxy();
    if (!saved) return;
    try {
      const latency = await bridge.testConnectivity("https://lrclib.net");
      connectivityMsg = i18n.t("network.connectedIn", { ms: latency });
    } catch (err) {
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
    statusBanner = i18n.t("banner.annotatorSaved");
  }

  async function saveLlmProfile(): Promise<void> {
    await bridge.saveLlmProfiles(
      [
        {
          id: "default-llm",
          displayName: llmModel || "Default LLM",
          kind: llmKind,
          baseUrl: llmBaseUrl.trim(),
          apiKey: llmApiKey.trim(),
          model: llmModel.trim(),
          temperature: 0.3,
          maxTokens: 2048,
        },
      ],
      "default-llm",
    );
    llmApiKey = "";
    hydrateSettingsForm(await bridge.getCoreSettingsView());
    statusBanner = i18n.t("banner.llmSaved");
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
    statusBanner = i18n.t("banner.translatorSaved");
  }

  async function handleClearCache(scope: CacheScope): Promise<void> {
    await bridge.clearCache(scope);
    assetsStore.setStorageStats(await bridge.getStorageStats());
    statusBanner = i18n.t("banner.cacheCleared", { scope });
  }

  async function runAssetAction(
    label: string,
    action: () => Promise<unknown>,
  ): Promise<void> {
    try {
      await action();
      assetsStore.setStorageStats(await bridge.getStorageStats());
      statusBanner = i18n.t("banner.actionCompleted", { action: label });
    } catch (err) {
      statusBanner = i18n.t("banner.actionFailed", {
        action: label,
        error: i18n.tError(err),
      });
    }
  }
</script>

<div class="dashboard">
  <aside class="sidebar">
    <div class="brand">
      <h1>{i18n.t("app.name")}</h1>
      <span class="badge">
        {overlayStore.capabilities.platform.toUpperCase()} · {bridge.isMock ? "MOCK" : "TAURI"}
      </span>
    </div>

    <nav class="nav-list" aria-label={i18n.t("nav.ariaLabel")}>
      <button
        type="button"
        class={["nav-item", { active: activeTab === "lyrics" }]}
        onclick={() => (activeTab = "lyrics")}
      >
        {i18n.t("nav.lyrics")}
      </button>
      <button
        type="button"
        class={["nav-item", { active: activeTab === "appearance" }]}
        onclick={() => (activeTab = "appearance")}
      >
        {i18n.t("nav.appearance")}
      </button>
      <button
        type="button"
        class={["nav-item", { active: activeTab === "network" }]}
        onclick={() => (activeTab = "network")}
      >
        {i18n.t("nav.network")}
      </button>
      <button
        type="button"
        class={["nav-item", { active: activeTab === "assets" }]}
        onclick={() => (activeTab = "assets")}
      >
        {i18n.t("nav.assets")}
      </button>
    </nav>

    <div class="sidebar-footer">
      <button
        type="button"
        class="btn-secondary"
        onclick={() => void bridge.setOverlayLocked(!overlayStore.windowState.locked)}
      >
        {overlayStore.windowState.locked
          ? i18n.t("sidebar.unlockOverlay")
          : i18n.t("sidebar.lockOverlay")}
      </button>
      <button
        type="button"
        class="btn-secondary"
        onclick={() => void bridge.setOverlayVisible(!overlayStore.windowState.visible)}
      >
        {overlayStore.windowState.visible
          ? i18n.t("sidebar.hideOverlay")
          : i18n.t("sidebar.showOverlay")}
      </button>
      <button
        type="button"
        class="btn-danger"
        title={i18n.t("sidebar.quitTitle")}
        onclick={() => void bridge.quitApp()}
      >
        {i18n.t("sidebar.quit")}
      </button>
      {#if bridge.isMock && bridge.mockControls}
        <button
          type="button"
          class="btn-secondary"
          onclick={() => bridge.mockControls?.togglePlayPause()}
        >
          {i18n.t("sidebar.mockPlayPause")}
        </button>
        <button
          type="button"
          class="btn-secondary"
          onclick={() => bridge.mockControls?.nextTrack()}
        >
          {i18n.t("sidebar.mockNextTrack")}
        </button>
      {/if}
    </div>
  </aside>

  <main class="content">
    {#if statusBanner}
      <div class="banner" role="status">
        <span>{statusBanner}</span>
        <button type="button" class="link-btn" onclick={() => (statusBanner = "")}>
          {i18n.t("common.dismiss")}
        </button>
      </div>
    {/if}

    {#if activeTab === "lyrics"}
      <section class="split-view">
        <div class="panel">
          <header class="panel-header">
            <div>
              <h2>{playbackStore.activeTrack?.title ?? i18n.t("lyrics.noActiveTrack")}</h2>
              <p class="muted">
                {playbackStore.activeTrack?.artist ?? i18n.t("lyrics.startPlayingHint")}
              </p>
            </div>
            <div class="inline-actions">
              <button
                type="button"
                class="btn-secondary"
                onclick={() => void bridge.adjustOffset(-200)}
              >
                {i18n.t("lyrics.offsetEarlier")}
              </button>
              <span class="muted">
                {i18n.t("lyrics.offsetMs", { ms: playbackStore.syncSnapshot?.appliedOffsetMs ?? 0 })}
              </span>
              <button
                type="button"
                class="btn-secondary"
                onclick={() => void bridge.adjustOffset(200)}
              >
                {i18n.t("lyrics.offsetLater")}
              </button>
              {#if playbackStore.activeTrack}
                <button
                  type="button"
                  class="btn-secondary"
                  onclick={() => void bridge.refetchLyrics(true)}
                >
                  {i18n.t("lyrics.refetch")}
                </button>
              {/if}
            </div>
          </header>

          {#if playbackStore.activeTrack}
            <div class="search-row">
              <input
                type="text"
                bind:value={searchKeyword}
                placeholder={i18n.t("lyrics.manualSearchPlaceholder")}
              />
              <button
                type="button"
                class="btn-secondary"
                disabled={isSearching}
                onclick={() => void runManualSearch()}
              >
                {isSearching ? i18n.t("common.searching") : i18n.t("common.search")}
              </button>
            </div>
          {/if}

          {#if searchCandidates.length > 0}
            <div class="candidate-list">
              {#each searchCandidates as cand (cand.candidateId)}
                <button
                  type="button"
                  class="lyric-row"
                  onclick={() => void bindCandidate(cand)}
                >
                  <span class="lyric-main">
                    {cand.title} — {cand.artist}
                    <span class="badge">
                      {cand.isSynced ? i18n.t("common.synced") : i18n.t("common.plain")}
                    </span>
                  </span>
                  <span class="lyric-sub">{cand.album ?? cand.sourceProvider}</span>
                </button>
              {/each}
            </div>
          {/if}

          {#if playbackStore.lyrics}
            <ul class="lyric-list">
              {#each playbackStore.lyrics.lines as line (line.index)}
                <li>
                  <button
                    type="button"
                    class={[
                      "lyric-row",
                      { current: playbackStore.syncSnapshot?.activeLineIndex === line.index },
                    ]}
                    onclick={() => void requestExplain(line)}
                  >
                    <span class="lyric-main">{line.text}</span>
                    {#if playbackStore.translationByLine.get(line.index)}
                      <span class="lyric-sub">{playbackStore.translationByLine.get(line.index)}</span>
                    {/if}
                  </button>
                </li>
              {/each}
            </ul>
          {:else}
            <p class="muted">{i18n.t("lyrics.emptyHint")}</p>
          {/if}
        </div>

        <div class="panel">
          <header class="panel-header">
            <h2>{i18n.t("explainer.title")}</h2>
            {#if explainerStore.isStreaming && explainerStore.activeRequestId}
              <button
                type="button"
                class="btn-secondary"
                onclick={() => void bridge.cancelExplain(explainerStore.activeRequestId!)}
              >
                {i18n.t("common.cancel")}
              </button>
            {/if}
          </header>

          {#if explainerStore.error}
            <p class="error-text">{i18n.tError(explainerStore.error)}</p>
          {:else if explainerStore.explanation}
            <div class="explain-card">
              <p>
                <strong>{i18n.t("explainer.literal")}:</strong>
                {explainerStore.explanation.literalTranslation}
              </p>
              <p>
                <strong>{i18n.t("explainer.idiomatic")}:</strong>
                {explainerStore.explanation.idiomaticTranslation}
              </p>

              {#if explainerStore.explanation.vocabulary.length > 0}
                <h3>{i18n.t("explainer.vocabulary")}</h3>
                <ul>
                  {#each explainerStore.explanation.vocabulary as item (item.surface)}
                    <li>
                      <strong>{item.surface}</strong> ({item.reading}) — {item.meaning}
                    </li>
                  {/each}
                </ul>
              {/if}

              {#if explainerStore.explanation.grammarPoints.length > 0}
                <h3>{i18n.t("explainer.grammar")}</h3>
                <ul>
                  {#each explainerStore.explanation.grammarPoints as gp (gp.pattern)}
                    <li>
                      <strong>{gp.pattern}</strong>
                      {#if gp.jlptLevel}
                        <span class="badge">{gp.jlptLevel}</span>
                      {/if}
                      : {gp.explanation}
                    </li>
                  {/each}
                </ul>
              {/if}

              {#if explainerStore.explanation.culturalNote}
                <h3>{i18n.t("explainer.culturalNote")}</h3>
                <p>{explainerStore.explanation.culturalNote}</p>
              {/if}
            </div>
          {:else if explainerStore.streamingMarkdown}
            <pre class="stream-box">{explainerStore.streamingMarkdown}</pre>
          {:else}
            <p class="muted">{i18n.t("explainer.emptyHint")}</p>
          {/if}
        </div>
      </section>
    {:else if activeTab === "appearance"}
      <section class="panel form-stack">
        <h2>{i18n.t("appearance.title")}</h2>
        <label class="field">
          <span>{i18n.t("appearance.uiLanguage")}</span>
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
          <span class="muted">{i18n.t("appearance.uiLanguageHint")}</span>
        </label>
        <label class="checkbox-row">
          <input
            type="checkbox"
            checked={overlayStore.uiSettings.showFurigana}
            onchange={(e) => void saveUiPatch({ showFurigana: e.currentTarget.checked })}
          />
          <span>{i18n.t("appearance.showFurigana")}</span>
        </label>
        <label class="checkbox-row">
          <input
            type="checkbox"
            checked={overlayStore.uiSettings.showRomaji}
            onchange={(e) => void saveUiPatch({ showRomaji: e.currentTarget.checked })}
          />
          <span>{i18n.t("appearance.showRomaji")}</span>
        </label>
        <label class="checkbox-row">
          <input
            type="checkbox"
            checked={overlayStore.uiSettings.showTranslation}
            onchange={(e) => void saveUiPatch({ showTranslation: e.currentTarget.checked })}
          />
          <span>{i18n.t("appearance.showTranslation")}</span>
        </label>
        <label class="checkbox-row">
          <input
            type="checkbox"
            checked={overlayStore.uiSettings.autoHideWhenPaused}
            onchange={(e) => void saveUiPatch({ autoHideWhenPaused: e.currentTarget.checked })}
          />
          <span>{i18n.t("appearance.autoHideWhenPaused")}</span>
        </label>
        <label class="field">
          <span>{i18n.t("appearance.fontSize", { size: overlayStore.uiSettings.fontSizePx })}</span>
          <input
            type="range"
            min="18"
            max="48"
            value={overlayStore.uiSettings.fontSizePx}
            oninput={(e) => void saveUiPatch({ fontSizePx: Number(e.currentTarget.value) })}
          />
        </label>
        <label class="field">
          <span>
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
            oninput={(e) => void saveUiPatch({ backgroundOpacity: Number(e.currentTarget.value) })}
          />
        </label>
        <label class="field">
          <span>
            {i18n.t("appearance.unlockHotkey", { hotkey: overlayStore.uiSettings.unlockHotkey })}
          </span>
          <input
            type="text"
            value={overlayStore.uiSettings.unlockHotkey}
            onchange={(e) => void saveUiPatch({ unlockHotkey: e.currentTarget.value.trim() })}
            placeholder="Ctrl+Alt+L"
          />
        </label>
        <label class="field">
          <span>{i18n.t("appearance.closeBehavior")}</span>
          <select
            value={overlayStore.uiSettings.closeBehavior}
            onchange={(e) =>
              void saveUiPatch({
                closeBehavior: e.currentTarget.value as CloseBehavior,
              })}
          >
            <option value="hideToTray">{i18n.t("appearance.closeBehavior.hideToTray")}</option>
            <option value="quit">{i18n.t("appearance.closeBehavior.quit")}</option>
          </select>
        </label>
      </section>
    {:else if activeTab === "network"}
      <section class="panel form-stack">
        <h2>{i18n.t("network.proxyTitle")}</h2>
        <label class="field">
          <span>{i18n.t("network.proxyMode")}</span>
          <select bind:value={proxyMode}>
            <option value="system">{i18n.t("network.proxyMode.system")}</option>
            <option value="direct">{i18n.t("network.proxyMode.direct")}</option>
            <option value="custom">{i18n.t("network.proxyMode.custom")}</option>
          </select>
        </label>

        {#if proxyMode === "custom"}
          <div class="inline-actions">
            <select bind:value={proxyScheme}>
              <option value="http">{i18n.t("network.proxyScheme.http")}</option>
              <option value="socks5">{i18n.t("network.proxyScheme.socks5")}</option>
              <option value="https">{i18n.t("network.proxyScheme.https")}</option>
            </select>
            <input type="text" bind:value={proxyHost} placeholder="127.0.0.1" />
            <input type="number" bind:value={proxyPort} min="1" max="65535" />
          </div>
          <p class="muted">{i18n.t("network.proxyTip")}</p>
        {/if}

        <div class="inline-actions">
          <button type="button" class="btn-primary" onclick={() => void saveProxy()}>
            {i18n.t("network.saveProxy")}
          </button>
          <button type="button" class="btn-secondary" onclick={() => void probeProxy()}>
            {i18n.t("network.testConnectivity")}
          </button>
          {#if connectivityMsg}
            <span class="muted">{connectivityMsg}</span>
          {/if}
        </div>

        <hr />

        <h2>{i18n.t("network.annotatorTitle")}</h2>
        <label class="field">
          <span>{i18n.t("network.romajiStyle")}</span>
          <select bind:value={romajiStyle}>
            <option value="hepburn">{i18n.t("network.romajiStyle.hepburn")}</option>
            <option value="kunrei">{i18n.t("network.romajiStyle.kunrei")}</option>
          </select>
        </label>
        <label class="checkbox-row">
          <input type="checkbox" bind:checked={enableLlmRefinement} />
          <span>{i18n.t("network.enableLlmRefinement")}</span>
        </label>
        <div>
          <button type="button" class="btn-primary" onclick={() => void saveAnnotator()}>
            {i18n.t("network.applyAnnotator")}
          </button>
        </div>

        <hr />

        <h2>{i18n.t("network.llmTitle")}</h2>
        <label class="field">
          <span>{i18n.t("network.llmProtocol")}</span>
          <select bind:value={llmKind}>
            <option value="openAiCompatible">{i18n.t("network.llmProtocol.openAi")}</option>
            <option value="geminiNative">{i18n.t("network.llmProtocol.gemini")}</option>
            <option value="anthropic">{i18n.t("network.llmProtocol.anthropic")}</option>
          </select>
        </label>
        <label class="field">
          <span>{i18n.t("network.baseUrl")}</span>
          <input type="text" bind:value={llmBaseUrl} placeholder="https://api.openai.com/v1" />
        </label>
        <label class="field">
          <span>{i18n.t("network.model")}</span>
          <input type="text" bind:value={llmModel} placeholder="gpt-4.1-mini / gemini-2.5-flash" />
        </label>
        <label class="field">
          <span>
            {i18n.t("network.apiKey")}
            {#if llmKeyMasked}
              <span class="badge">{i18n.t("network.apiKeyStored", { masked: llmKeyMasked })}</span>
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
        <div>
          <button type="button" class="btn-primary" onclick={() => void saveLlmProfile()}>
            {i18n.t("network.saveLlm")}
          </button>
        </div>

        <hr />

        <h2>{i18n.t("network.translatorTitle")}</h2>
        <label class="field">
          <span>{i18n.t("network.translatorProvider")}</span>
          <select bind:value={translatorMode}>
            <option value="none">{i18n.t("network.translator.none")}</option>
            <option value="llmBatch">{i18n.t("network.translator.llmBatch")}</option>
            <option value="azure">{i18n.t("network.translator.azure")}</option>
            <option value="google">{i18n.t("network.translator.google")}</option>
            <option value="deepL">{i18n.t("network.translator.deepL")}</option>
          </select>
        </label>
        <label class="field">
          <span>{i18n.t("network.targetLang")}</span>
          <input type="text" bind:value={targetLang} placeholder="zh-CN" />
        </label>
        {#if translatorMode === "azure"}
          <label class="field">
            <span>{i18n.t("network.azureRegion")}</span>
            <input type="text" bind:value={translatorRegion} placeholder="eastasia" />
          </label>
        {/if}
        {#if translatorMode === "azure" || translatorMode === "google" || translatorMode === "deepL"}
          <label class="field">
            <span>
              {i18n.t("network.translatorApiKey")}
              {#if translatorHasKey}
                <span class="badge">{i18n.t("network.storedInKeychain")}</span>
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
        <div>
          <button type="button" class="btn-primary" onclick={() => void saveTranslator()}>
            {i18n.t("network.saveTranslator")}
          </button>
        </div>
      </section>
    {:else}
      <section class="panel form-stack">
        <h2>{i18n.t("assets.autoTitle")}</h2>
        <p class="muted">{i18n.t("assets.autoDesc")}</p>
        <label class="checkbox-row">
          <input
            type="checkbox"
            checked={autoLoadOnJapaneseTrack}
            onchange={(e) =>
              void saveAnnotator({ autoLoadOnJapaneseTrack: e.currentTarget.checked })}
          />
          <span>{i18n.t("assets.autoLoadToggle")}</span>
        </label>
        <label class="field">
          <span>{i18n.t("assets.idleUnloadLabel")}</span>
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

        <hr />

        <h2>{i18n.t("assets.dictionariesTitle")}</h2>
        {#each assetsStore.items as asset (asset.id)}
          <div class="asset-card">
            <div>
              <div class="inline-actions">
                <strong>{i18n.tAssetName(asset)}</strong>
                {#if preferredDictionaryId === asset.id || (!preferredDictionaryId && asset.id === "ja-ipadic-v1" && (asset.state.status === "installed" || asset.state.status === "loaded"))}
                  <span class="badge">{i18n.t("common.default")}</span>
                {/if}
              </div>
              <p class="muted">{i18n.tAssetDescription(asset)}</p>
              <span class="badge">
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
              {#if assetsStore.progressById[asset.id]}
                <p class="muted">
                  {i18n.t("assets.downloadProgress", {
                    downloaded: formatBytes(assetsStore.progressById[asset.id].downloadedBytes),
                    total: assetsStore.progressById[asset.id].totalBytes
                      ? ` / ${formatBytes(assetsStore.progressById[asset.id].totalBytes!)}`
                      : "",
                    speed: formatBytes(assetsStore.progressById[asset.id].speedBps),
                  })}
                </p>
              {/if}
            </div>
            <div class="inline-actions">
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
                  {i18n.t("assets.downloadBtn", { size: formatBytes(asset.expectedBytes) })}
                </button>
              {:else if asset.state.status === "downloading"}
                <button
                  type="button"
                  class="btn-secondary"
                  onclick={() =>
                    void runAssetAction(
                      i18n.t("banner.actionCancelDownload", { name: i18n.tAssetName(asset) }),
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
                        i18n.t("banner.actionSetDefault", { name: i18n.tAssetName(asset) }),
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
          <div class="inline-actions" style:margin-top="0.6rem">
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

        <hr />

        <h2>{i18n.t("assets.storageTitle")}</h2>
        <div class="stats-grid">
          <div class="stat-box">
            <span class="muted">{i18n.t("assets.storageCache")}</span>
            <strong>{formatBytes(assetsStore.storageStats.cacheBytes)}</strong>
          </div>
          <div class="stat-box">
            <span class="muted">{i18n.t("assets.storageUserdata")}</span>
            <strong>{formatBytes(assetsStore.storageStats.userdataBytes)}</strong>
          </div>
          <div class="stat-box">
            <span class="muted">{i18n.t("assets.storageAssets")}</span>
            <strong>{formatBytes(assetsStore.storageStats.assetsBytes)}</strong>
          </div>
        </div>
        <div class="inline-actions">
          <button
            type="button"
            class="btn-secondary"
            onclick={() => void handleClearCache("all")}
          >
            {i18n.t("assets.clearCacheBtn")}
          </button>
        </div>
      </section>
    {/if}
  </main>
</div>

<style>
  .dashboard {
    display: grid;
    grid-template-columns: 220px 1fr;
    min-height: 100vh;
    background: var(--surface-bg);
    color: var(--text-primary);
  }

  .sidebar {
    border-right: 1px solid var(--border-subtle);
    padding: 1rem;
    display: flex;
    flex-direction: column;
    gap: 1rem;
    background: var(--panel-bg);
  }

  .brand h1 {
    margin: 0 0 0.35rem;
    font-size: 1.1rem;
  }

  .nav-list {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    flex: 1;
  }

  .nav-item {
    text-align: left;
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-primary);
    padding: 0.55rem 0.75rem;
    border-radius: 8px;
    cursor: pointer;
    font-size: 0.9rem;
  }

  .nav-item.active {
    background: color-mix(in srgb, var(--accent-color) 16%, transparent);
    border-color: color-mix(in srgb, var(--accent-color) 40%, transparent);
    font-weight: 600;
  }

  .sidebar-footer {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  .content {
    padding: 1.25rem;
    display: flex;
    flex-direction: column;
    gap: 1rem;
    overflow: auto;
  }

  .split-view {
    display: grid;
    grid-template-columns: 1.15fr 0.85fr;
    gap: 1rem;
    align-items: start;
  }

  .panel {
    background: var(--panel-bg);
    border: 1px solid var(--border-subtle);
    border-radius: 12px;
    padding: 1rem 1.25rem;
  }

  .panel-header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 0.75rem;
    margin-bottom: 0.85rem;
  }

  .panel-header h2 {
    margin: 0;
    font-size: 1.05rem;
  }

  .search-row {
    display: flex;
    gap: 0.5rem;
    margin-bottom: 0.75rem;
  }

  .search-row input {
    flex: 1;
  }

  .candidate-list {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    margin-bottom: 0.85rem;
    padding-bottom: 0.75rem;
    border-bottom: 1px dashed var(--border-subtle);
  }

  .lyric-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }

  .lyric-row {
    width: 100%;
    text-align: left;
    border: 1px solid var(--border-subtle);
    background: transparent;
    color: var(--text-primary);
    border-radius: 8px;
    padding: 0.6rem 0.75rem;
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
  }

  .lyric-row.current {
    border-color: var(--accent-color);
    background: color-mix(in srgb, var(--accent-color) 12%, transparent);
  }

  .lyric-main {
    font-weight: 600;
  }

  .lyric-sub {
    font-size: 0.84rem;
    color: var(--text-muted);
  }

  .form-stack {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
    max-width: 720px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    font-size: 0.9rem;
  }

  .checkbox-row {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    font-size: 0.92rem;
    cursor: pointer;
  }

  .inline-actions {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    flex-wrap: wrap;
  }

  .btn-primary,
  .btn-secondary {
    border-radius: 8px;
    padding: 0.45rem 0.85rem;
    font-size: 0.85rem;
    cursor: pointer;
  }

  .btn-primary {
    border: none;
    background: var(--accent-color);
    color: #ffffff;
    font-weight: 600;
  }

  .btn-secondary {
    border: 1px solid var(--border-subtle);
    background: transparent;
    color: var(--text-primary);
  }

  .btn-danger {
    border: 1px solid color-mix(in srgb, #ef4444 45%, transparent);
    background: color-mix(in srgb, #ef4444 10%, transparent);
    color: #ef4444;
    border-radius: 8px;
    padding: 0.45rem 0.85rem;
    font-size: 0.85rem;
    font-weight: 600;
    cursor: pointer;
  }

  .btn-danger:hover {
    background: color-mix(in srgb, #ef4444 18%, transparent);
  }

  .badge {
    display: inline-block;
    font-size: 0.72rem;
    padding: 0.15rem 0.45rem;
    border-radius: 999px;
    border: 1px solid var(--border-subtle);
    color: var(--text-muted);
  }

  .asset-card {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 1rem;
    padding: 0.75rem;
    border: 1px solid var(--border-subtle);
    border-radius: 10px;
  }

  .stats-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.75rem;
  }

  .stat-box {
    border: 1px solid var(--border-subtle);
    border-radius: 10px;
    padding: 0.75rem;
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }

  .stream-box {
    white-space: pre-wrap;
    font-family: inherit;
    font-size: 0.9rem;
    margin: 0;
  }

  .banner {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 0.6rem 0.9rem;
    border-radius: 8px;
    background: color-mix(in srgb, var(--accent-color) 14%, transparent);
    border: 1px solid color-mix(in srgb, var(--accent-color) 35%, transparent);
  }

  .link-btn {
    border: none;
    background: transparent;
    color: var(--accent-color);
    cursor: pointer;
    font-weight: 600;
  }

  .muted {
    color: var(--text-muted);
    margin: 0;
    font-size: 0.85rem;
  }

  .error-text {
    color: #ef4444;
  }

  .advanced-box {
    border: 1px dashed var(--border-subtle);
    border-radius: 8px;
    padding: 0.6rem 0.85rem;
  }

  .advanced-box summary {
    cursor: pointer;
  }
</style>
