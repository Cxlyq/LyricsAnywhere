<script lang="ts">
  import { getDesktopBridge } from "../../bridge/client";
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
      statusBanner = `Manual search failed: ${(err as CoreError).message ?? String(err)}`;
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
      statusBanner = `Selected lyrics: ${candidate.title} (${candidate.artist})`;
    } catch (err) {
      statusBanner = `Failed to bind lyrics: ${(err as CoreError).message ?? String(err)}`;
    }
  }

  async function saveUiPatch(patch: Partial<DesktopUiSettings>): Promise<void> {
    const next: DesktopUiSettings = { ...overlayStore.uiSettings, ...patch };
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
      statusBanner = "Network proxy updated and persisted.";
      return true;
    } catch (err) {
      const coreErr = err as CoreError;
      const detail = coreErr.detail ? ` (${coreErr.detail})` : "";
      connectivityMsg = `Invalid proxy config: ${coreErr.message ?? String(err)}${detail}`;
      return false;
    }
  }

  async function probeProxy(): Promise<void> {
    connectivityMsg = "Applying proxy and testing connectivity...";
    const saved = await saveProxy();
    if (!saved) return;
    try {
      const latency = await bridge.testConnectivity("https://lrclib.net");
      connectivityMsg = `Connected to lrclib.net in ${latency} ms`;
    } catch (err) {
      const coreErr = err as CoreError;
      const detail = coreErr.detail ? ` — ${coreErr.detail}` : "";
      connectivityMsg = `Probe failed: ${coreErr.message ?? String(err)}${detail}`;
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
    statusBanner = "Japanese dictionary & annotator settings applied.";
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
    statusBanner = "LLM profile saved (API key stored in OS Credential Manager).";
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
    statusBanner = "Translation provider saved.";
  }

  async function handleClearCache(scope: CacheScope): Promise<void> {
    await bridge.clearCache(scope);
    assetsStore.setStorageStats(await bridge.getStorageStats());
    statusBanner = `Cleared ${scope} cache.`;
  }

  async function runAssetAction(
    label: string,
    action: () => Promise<unknown>,
  ): Promise<void> {
    try {
      await action();
      assetsStore.setStorageStats(await bridge.getStorageStats());
      statusBanner = `${label} completed.`;
    } catch (err) {
      const coreErr = err as CoreError;
      const detail = coreErr.detail ? ` — ${coreErr.detail}` : "";
      statusBanner = `${label} failed: ${coreErr.message ?? String(err)}${detail}`;
    }
  }
</script>

<div class="dashboard">
  <aside class="sidebar">
    <div class="brand">
      <h1>LyricsAnywhere</h1>
      <span class="badge">
        {overlayStore.capabilities.platform.toUpperCase()} · {bridge.isMock ? "MOCK" : "TAURI"}
      </span>
    </div>

    <nav class="nav-list" aria-label="Main navigation">
      <button
        type="button"
        class={["nav-item", { active: activeTab === "lyrics" }]}
        onclick={() => (activeTab = "lyrics")}
      >
        Lyrics & AI Explainer
      </button>
      <button
        type="button"
        class={["nav-item", { active: activeTab === "appearance" }]}
        onclick={() => (activeTab = "appearance")}
      >
        Overlay Style
      </button>
      <button
        type="button"
        class={["nav-item", { active: activeTab === "network" }]}
        onclick={() => (activeTab = "network")}
      >
        Proxy & AI Services
      </button>
      <button
        type="button"
        class={["nav-item", { active: activeTab === "assets" }]}
        onclick={() => (activeTab = "assets")}
      >
        Assets & Storage
      </button>
    </nav>

    <div class="sidebar-footer">
      <button
        type="button"
        class="btn-secondary"
        onclick={() => void bridge.setOverlayLocked(!overlayStore.windowState.locked)}
      >
        {overlayStore.windowState.locked ? "Unlock Overlay" : "Lock Overlay"}
      </button>
      <button
        type="button"
        class="btn-secondary"
        onclick={() => void bridge.setOverlayVisible(!overlayStore.windowState.visible)}
      >
        {overlayStore.windowState.visible ? "Hide Overlay" : "Show Overlay"}
      </button>
      <button
        type="button"
        class="btn-danger"
        title="Exit LyricsAnywhere completely (closes both Main window and Floating Overlay)"
        onclick={() => void bridge.quitApp()}
      >
        Quit LyricsAnywhere
      </button>
      {#if bridge.isMock && bridge.mockControls}
        <button
          type="button"
          class="btn-secondary"
          onclick={() => bridge.mockControls?.togglePlayPause()}
        >
          Mock Play/Pause
        </button>
        <button
          type="button"
          class="btn-secondary"
          onclick={() => bridge.mockControls?.nextTrack()}
        >
          Mock Next Track
        </button>
      {/if}
    </div>
  </aside>

  <main class="content">
    {#if statusBanner}
      <div class="banner" role="status">
        <span>{statusBanner}</span>
        <button type="button" class="link-btn" onclick={() => (statusBanner = "")}>
          Dismiss
        </button>
      </div>
    {/if}

    {#if activeTab === "lyrics"}
      <section class="split-view">
        <div class="panel">
          <header class="panel-header">
            <div>
              <h2>{playbackStore.activeTrack?.title ?? "No Active Track"}</h2>
              <p class="muted">
                {playbackStore.activeTrack?.artist ?? "Start playing a track on your system (Spotify, Edge, etc.)"}
              </p>
            </div>
            <div class="inline-actions">
              <button
                type="button"
                class="btn-secondary"
                onclick={() => void bridge.adjustOffset(-200)}
              >
                -200ms
              </button>
              <span class="muted">
                {playbackStore.syncSnapshot?.appliedOffsetMs ?? 0}ms
              </span>
              <button
                type="button"
                class="btn-secondary"
                onclick={() => void bridge.adjustOffset(200)}
              >
                +200ms
              </button>
              {#if playbackStore.activeTrack}
                <button
                  type="button"
                  class="btn-secondary"
                  onclick={() => void bridge.refetchLyrics(true)}
                >
                  Refetch
                </button>
              {/if}
            </div>
          </header>

          {#if playbackStore.activeTrack}
            <div class="search-row">
              <input
                type="text"
                bind:value={searchKeyword}
                placeholder="Manual lyrics search keyword..."
              />
              <button
                type="button"
                class="btn-secondary"
                disabled={isSearching}
                onclick={() => void runManualSearch()}
              >
                {isSearching ? "Searching..." : "Search"}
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
                    <span class="badge">{cand.isSynced ? "Synced" : "Plain"}</span>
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
            <p class="muted">Click any lyric line once loaded to inspect vocabulary and grammar.</p>
          {/if}
        </div>

        <div class="panel">
          <header class="panel-header">
            <h2>AI Line Explainer</h2>
            {#if explainerStore.isStreaming && explainerStore.activeRequestId}
              <button
                type="button"
                class="btn-secondary"
                onclick={() => void bridge.cancelExplain(explainerStore.activeRequestId!)}
              >
                Cancel
              </button>
            {/if}
          </header>

          {#if explainerStore.error}
            <p class="error-text">{explainerStore.error.message}</p>
          {:else if explainerStore.explanation}
            <div class="explain-card">
              <p><strong>Literal:</strong> {explainerStore.explanation.literalTranslation}</p>
              <p><strong>Idiomatic:</strong> {explainerStore.explanation.idiomaticTranslation}</p>

              {#if explainerStore.explanation.vocabulary.length > 0}
                <h3>Vocabulary</h3>
                <ul>
                  {#each explainerStore.explanation.vocabulary as item (item.surface)}
                    <li>
                      <strong>{item.surface}</strong> ({item.reading}) — {item.meaning}
                    </li>
                  {/each}
                </ul>
              {/if}

              {#if explainerStore.explanation.grammarPoints.length > 0}
                <h3>Grammar</h3>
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
            </div>
          {:else if explainerStore.streamingMarkdown}
            <pre class="stream-box">{explainerStore.streamingMarkdown}</pre>
          {:else}
            <p class="muted">Select any lyric line on the left to trigger on-demand LLM analysis.</p>
          {/if}
        </div>
      </section>
    {:else if activeTab === "appearance"}
      <section class="panel form-stack">
        <h2>Floating Overlay Appearance</h2>
        <label class="checkbox-row">
          <input
            type="checkbox"
            checked={overlayStore.uiSettings.showFurigana}
            onchange={(e) => void saveUiPatch({ showFurigana: e.currentTarget.checked })}
          />
          <span>Show Japanese Furigana (Ruby)</span>
        </label>
        <label class="checkbox-row">
          <input
            type="checkbox"
            checked={overlayStore.uiSettings.showRomaji}
            onchange={(e) => void saveUiPatch({ showRomaji: e.currentTarget.checked })}
          />
          <span>Show Romaji</span>
        </label>
        <label class="checkbox-row">
          <input
            type="checkbox"
            checked={overlayStore.uiSettings.showTranslation}
            onchange={(e) => void saveUiPatch({ showTranslation: e.currentTarget.checked })}
          />
          <span>Show Translation</span>
        </label>
        <label class="checkbox-row">
          <input
            type="checkbox"
            checked={overlayStore.uiSettings.autoHideWhenPaused}
            onchange={(e) => void saveUiPatch({ autoHideWhenPaused: e.currentTarget.checked })}
          />
          <span>Auto-hide overlay when paused or stopped</span>
        </label>
        <label class="field">
          <span>Font Size ({overlayStore.uiSettings.fontSizePx}px)</span>
          <input
            type="range"
            min="18"
            max="48"
            value={overlayStore.uiSettings.fontSizePx}
            oninput={(e) => void saveUiPatch({ fontSizePx: Number(e.currentTarget.value) })}
          />
        </label>
        <label class="field">
          <span>Background Opacity ({Math.round(overlayStore.uiSettings.backgroundOpacity * 100)}%)</span>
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
          <span>Global Unlock Shortcut (current: {overlayStore.uiSettings.unlockHotkey})</span>
          <input
            type="text"
            value={overlayStore.uiSettings.unlockHotkey}
            onchange={(e) => void saveUiPatch({ unlockHotkey: e.currentTarget.value.trim() })}
            placeholder="Ctrl+Alt+L"
          />
        </label>
        <label class="field">
          <span>Main Window Close Button Behavior</span>
          <select
            value={overlayStore.uiSettings.closeBehavior}
            onchange={(e) =>
              void saveUiPatch({
                closeBehavior: e.currentTarget.value as CloseBehavior,
              })}
          >
            <option value="hideToTray">Minimize to System Tray (keep floating lyrics)</option>
            <option value="quit">Quit Application Completely</option>
          </select>
        </label>
      </section>
    {:else if activeTab === "network"}
      <section class="panel form-stack">
        <h2>Global Network Proxy</h2>
        <label class="field">
          <span>Proxy Mode</span>
          <select bind:value={proxyMode}>
            <option value="system">System Proxy</option>
            <option value="direct">Direct (No Proxy)</option>
            <option value="custom">Custom Proxy</option>
          </select>
        </label>

        {#if proxyMode === "custom"}
          <div class="inline-actions">
            <select bind:value={proxyScheme}>
              <option value="http">HTTP (HTTP/HTTPS traffic — v2rayN / Clash)</option>
              <option value="socks5">SOCKS5 (SOCKS5h — v2rayN / Clash)</option>
              <option value="https">HTTPS (TLS-encrypted proxy server)</option>
            </select>
            <input type="text" bind:value={proxyHost} placeholder="127.0.0.1" />
            <input type="number" bind:value={proxyPort} min="1" max="65535" />
          </div>
          <p class="muted">
            Tip: Local proxy apps on 127.0.0.1 (e.g. v2rayN, Clash) use HTTP or SOCKS5 even when accessing HTTPS websites. Only choose HTTPS if the proxy server itself requires TLS.
          </p>
        {/if}

        <div class="inline-actions">
          <button type="button" class="btn-primary" onclick={() => void saveProxy()}>
            Save Proxy
          </button>
          <button type="button" class="btn-secondary" onclick={() => void probeProxy()}>
            Test Connectivity
          </button>
          {#if connectivityMsg}
            <span class="muted">{connectivityMsg}</span>
          {/if}
        </div>

        <hr />

        <h2>Japanese Annotator</h2>
        <label class="field">
          <span>Romaji Style</span>
          <select bind:value={romajiStyle}>
            <option value="hepburn">Modified Hepburn</option>
            <option value="kunrei">Kunrei-shiki</option>
          </select>
        </label>
        <label class="checkbox-row">
          <input type="checkbox" bind:checked={enableLlmRefinement} />
          <span>Enable LLM Ateji (artistic reading) refinement</span>
        </label>
        <div>
          <button type="button" class="btn-primary" onclick={() => void saveAnnotator()}>
            Apply Annotator Settings
          </button>
        </div>

        <hr />

        <h2>LLM Profile (Line Explainer & LLM Batch Translation)</h2>
        <label class="field">
          <span>Protocol</span>
          <select bind:value={llmKind}>
            <option value="openAiCompatible">OpenAI Compatible (ChatGPT / DeepSeek / Ollama)</option>
            <option value="geminiNative">Google Gemini Native</option>
            <option value="anthropic">Anthropic Messages</option>
          </select>
        </label>
        <label class="field">
          <span>Base URL</span>
          <input type="text" bind:value={llmBaseUrl} placeholder="https://api.openai.com/v1" />
        </label>
        <label class="field">
          <span>Model</span>
          <input type="text" bind:value={llmModel} placeholder="gpt-4.1-mini / gemini-2.5-flash" />
        </label>
        <label class="field">
          <span>
            API Key
            {#if llmKeyMasked}
              <span class="badge">Stored: {llmKeyMasked}</span>
            {/if}
          </span>
          <input
            type="password"
            bind:value={llmApiKey}
            placeholder={llmKeyMasked ? "Leave blank to keep stored key" : "Enter API key"}
          />
        </label>
        <div>
          <button type="button" class="btn-primary" onclick={() => void saveLlmProfile()}>
            Save LLM Profile
          </button>
        </div>

        <hr />

        <h2>Translation Provider</h2>
        <label class="field">
          <span>Provider</span>
          <select bind:value={translatorMode}>
            <option value="none">Disabled</option>
            <option value="llmBatch">LLM Whole-Song Batch (uses Default LLM Profile)</option>
            <option value="azure">Azure AI Translator</option>
            <option value="google">Google Cloud Translation</option>
            <option value="deepL">DeepL API</option>
          </select>
        </label>
        <label class="field">
          <span>Target Language</span>
          <input type="text" bind:value={targetLang} placeholder="zh-CN" />
        </label>
        {#if translatorMode === "azure"}
          <label class="field">
            <span>Azure Region</span>
            <input type="text" bind:value={translatorRegion} placeholder="eastasia" />
          </label>
        {/if}
        {#if translatorMode === "azure" || translatorMode === "google" || translatorMode === "deepL"}
          <label class="field">
            <span>
              Translator API Key
              {#if translatorHasKey}
                <span class="badge">Stored in Keychain</span>
              {/if}
            </span>
            <input
              type="password"
              bind:value={translatorApiKey}
              placeholder={translatorHasKey ? "Leave blank to keep stored key" : "Enter API key"}
            />
          </label>
        {/if}
        <div>
          <button type="button" class="btn-primary" onclick={() => void saveTranslator()}>
            Save Translator
          </button>
        </div>
      </section>
    {:else}
      <section class="panel form-stack">
        <h2>Automatic Dictionary Management</h2>
        <p class="muted">
          Dictionaries are loaded automatically when a Japanese song needs Furigana, cached for instant replay, and released from memory once idle.
        </p>
        <label class="checkbox-row">
          <input
            type="checkbox"
            checked={autoLoadOnJapaneseTrack}
            onchange={(e) =>
              void saveAnnotator({ autoLoadOnJapaneseTrack: e.currentTarget.checked })}
          />
          <span>Automatically load dictionary for Japanese songs (Recommended)</span>
        </label>
        <label class="field">
          <span>Auto-release dictionary memory when idle</span>
          <select
            value={idleUnloadSecs}
            onchange={(e) =>
              void saveAnnotator({ idleUnloadSecs: Number(e.currentTarget.value) })}
          >
            <option value={60}>After 1 minute</option>
            <option value={300}>After 5 minutes (Recommended)</option>
            <option value={900}>After 15 minutes</option>
            <option value={0}>Keep in memory (Never auto-unload)</option>
          </select>
        </label>

        <hr />

        <h2>Japanese Dictionaries</h2>
        {#each assetsStore.items as asset (asset.id)}
          <div class="asset-card">
            <div>
              <div class="inline-actions">
                <strong>{asset.displayName}</strong>
                {#if preferredDictionaryId === asset.id || (!preferredDictionaryId && asset.id === "ja-ipadic-v1" && (asset.state.status === "installed" || asset.state.status === "loaded"))}
                  <span class="badge">Default</span>
                {/if}
              </div>
              <p class="muted">{asset.description}</p>
              <span class="badge">
                {#if asset.state.status === "loaded"}
                  Active in memory
                {:else if asset.state.status === "installed"}
                  Ready on disk (auto-loads on demand)
                {:else if asset.state.status === "loading"}
                  Loading...
                {:else if asset.state.status === "verifying"}
                  Extracting & verifying...
                {:else if asset.state.status === "downloading"}
                  Downloading...
                {:else if asset.state.status === "failed"}
                  Failed: {asset.state.reason}
                {:else}
                  Not installed
                {/if}
              </span>
              {#if assetsStore.progressById[asset.id]}
                <p class="muted">
                  Downloading: {formatBytes(assetsStore.progressById[asset.id].downloadedBytes)}
                  {#if assetsStore.progressById[asset.id].totalBytes}
                    / {formatBytes(assetsStore.progressById[asset.id].totalBytes!)}
                  {/if}
                  ({formatBytes(assetsStore.progressById[asset.id].speedBps)}/s)
                </p>
              {/if}
            </div>
            <div class="inline-actions">
              {#if asset.state.status === "notInstalled" || asset.state.status === "failed"}
                <button
                  type="button"
                  class="btn-primary"
                  onclick={() =>
                    void runAssetAction(`Download ${asset.displayName}`, () =>
                      bridge.downloadAsset(asset.id),
                    )}
                >
                  Download ({formatBytes(asset.expectedBytes)})
                </button>
              {:else if asset.state.status === "downloading"}
                <button
                  type="button"
                  class="btn-secondary"
                  onclick={() =>
                    void runAssetAction(`Cancel ${asset.displayName}`, () =>
                      bridge.cancelAssetDownload(asset.id),
                    )}
                >
                  Cancel
                </button>
              {:else if asset.state.status === "verifying" || asset.state.status === "loading"}
                <span class="muted">Working...</span>
              {:else if asset.state.status === "installed" || asset.state.status === "loaded"}
                {#if preferredDictionaryId !== asset.id}
                  <button
                    type="button"
                    class="btn-primary"
                    onclick={() =>
                      void runAssetAction(`Set ${asset.displayName} as default`, () =>
                        saveAnnotator({ preferredDictionaryId: asset.id }),
                      )}
                  >
                    Set as Default
                  </button>
                {/if}
                <button
                  type="button"
                  class="btn-secondary"
                  onclick={() =>
                    void runAssetAction(`Uninstall ${asset.displayName}`, () =>
                      bridge.uninstallAsset(asset.id),
                    )}
                >
                  Uninstall
                </button>
              {/if}
            </div>
          </div>
        {/each}

        <details class="advanced-box">
          <summary class="muted">Advanced manual memory controls</summary>
          <div class="inline-actions" style:margin-top="0.6rem">
            {#each assetsStore.items as asset (asset.id)}
              {#if asset.state.status === "installed"}
                <button
                  type="button"
                  class="btn-secondary"
                  onclick={() =>
                    void runAssetAction(`Load ${asset.displayName}`, () =>
                      bridge.loadAsset(asset.id),
                    )}
                >
                  Preload {asset.id}
                </button>
              {:else if asset.state.status === "loaded"}
                <button
                  type="button"
                  class="btn-secondary"
                  onclick={() =>
                    void runAssetAction(`Release ${asset.displayName}`, () =>
                      bridge.unloadAsset(asset.id),
                    )}
                >
                  Release {asset.id} from RAM
                </button>
              {/if}
            {/each}
          </div>
        </details>

        <hr />

        <h2>Storage Breakdown</h2>
        <div class="stats-grid">
          <div class="stat-box">
            <span class="muted">Cache (`cache.db`)</span>
            <strong>{formatBytes(assetsStore.storageStats.cacheBytes)}</strong>
          </div>
          <div class="stat-box">
            <span class="muted">User Data (`userdata.db`)</span>
            <strong>{formatBytes(assetsStore.storageStats.userdataBytes)}</strong>
          </div>
          <div class="stat-box">
            <span class="muted">Assets (`assets_dir`)</span>
            <strong>{formatBytes(assetsStore.storageStats.assetsBytes)}</strong>
          </div>
        </div>
        <div class="inline-actions">
          <button
            type="button"
            class="btn-secondary"
            onclick={() => void handleClearCache("all")}
          >
            Clear Disposable Cache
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
