<script lang="ts">
  import { getDesktopBridge } from "../../bridge/client";
  import { assetsStore } from "../../state/assets.svelte";
  import { explainerStore } from "../../state/explainer.svelte";
  import { overlayStore } from "../../state/overlay.svelte";
  import { playbackStore } from "../../state/playback.svelte";
  import type {
    CacheScope,
    CoreError,
    LyricLine,
    ProxyConfig,
    RomajiStyle,
  } from "../../types/core";
  import type { CoreSettingsView, DesktopUiSettings } from "../../types/desktop";

  type TabId = "lyrics" | "appearance" | "network" | "assets";

  const bridge = getDesktopBridge();

  let activeTab = $state<TabId>("lyrics");
  let coreSettings = $state<CoreSettingsView | null>(null);
  let connectivityMsg = $state<string>("");
  let proxyMode = $state<ProxyConfig["mode"]>("system");
  let proxyScheme = $state<"http" | "https" | "socks5">("socks5");
  let proxyHost = $state<string>("127.0.0.1");
  let proxyPort = $state<number>(10808);
  let targetLang = $state<string>("zh-CN");
  let romajiStyle = $state<RomajiStyle>("hepburn");
  let enableLlmRefinement = $state<boolean>(true);
  let statusBanner = $state<string>("");

  function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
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

      coreSettings = settingsView;
      targetLang = settingsView.targetLang;
      romajiStyle = settingsView.annotator.romajiStyle;
      enableLlmRefinement = settingsView.annotator.enableLlmRefinement;
      proxyMode = settingsView.network.proxy.mode;
      if (settingsView.network.proxy.mode === "custom") {
        proxyScheme = settingsView.network.proxy.scheme;
        proxyHost = settingsView.network.proxy.host;
        proxyPort = settingsView.network.proxy.port;
      }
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

  async function saveUiPatch(patch: Partial<DesktopUiSettings>): Promise<void> {
    const next: DesktopUiSettings = { ...overlayStore.uiSettings, ...patch };
    await bridge.updateUiSettings(next);
  }

  async function saveProxy(): Promise<void> {
    if (!coreSettings) return;
    const proxy: ProxyConfig =
      proxyMode === "custom"
        ? { mode: "custom", scheme: proxyScheme, host: proxyHost, port: Number(proxyPort) }
        : { mode: proxyMode };

    await bridge.updateNetworkConfig({
      ...coreSettings.network,
      proxy,
    });
    statusBanner = "Network proxy updated.";
  }

  async function probeProxy(): Promise<void> {
    connectivityMsg = "Testing connectivity...";
    try {
      const latency = await bridge.testConnectivity("https://lrclib.net");
      connectivityMsg = `Connected to lrclib.net in ${latency} ms`;
    } catch (err) {
      connectivityMsg = `Probe failed: ${(err as CoreError).message ?? String(err)}`;
    }
  }

  async function saveAnnotator(): Promise<void> {
    if (!coreSettings) return;
    await bridge.updateAnnotatorConfig({
      ...coreSettings.annotator,
      romajiStyle,
      enableLlmRefinement,
    });
    statusBanner = "Japanese annotator settings applied.";
  }

  async function handleClearCache(scope: CacheScope): Promise<void> {
    await bridge.clearCache(scope);
    assetsStore.setStorageStats(await bridge.getStorageStats());
    statusBanner = `Cleared ${scope} cache.`;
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
        Proxy & Annotator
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
                {playbackStore.activeTrack?.artist ?? "Start playing a track on your system"}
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
            </div>
          </header>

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
              <option value="socks5">SOCKS5</option>
              <option value="http">HTTP</option>
              <option value="https">HTTPS</option>
            </select>
            <input type="text" bind:value={proxyHost} placeholder="127.0.0.1" />
            <input type="number" bind:value={proxyPort} min="1" max="65535" />
          </div>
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
      </section>
    {:else}
      <section class="panel form-stack">
        <h2>Manageable Large Assets</h2>
        {#each assetsStore.items as asset (asset.id)}
          <div class="asset-card">
            <div>
              <strong>{asset.displayName}</strong>
              <p class="muted">{asset.description}</p>
              <span class="badge">Status: {asset.state.status}</span>
            </div>
            <div class="inline-actions">
              {#if asset.state.status === "notInstalled" || asset.state.status === "failed"}
                <button
                  type="button"
                  class="btn-primary"
                  onclick={() => void bridge.downloadAsset(asset.id)}
                >
                  Download ({formatBytes(asset.expectedBytes)})
                </button>
              {:else if asset.state.status === "installed"}
                <button
                  type="button"
                  class="btn-primary"
                  onclick={() => void bridge.loadAsset(asset.id)}
                >
                  Load into RAM
                </button>
                <button
                  type="button"
                  class="btn-secondary"
                  onclick={() => void bridge.uninstallAsset(asset.id)}
                >
                  Uninstall
                </button>
              {:else if asset.state.status === "loaded"}
                <button
                  type="button"
                  class="btn-secondary"
                  onclick={() => void bridge.unloadAsset(asset.id)}
                >
                  Unload RAM
                </button>
                <button
                  type="button"
                  class="btn-secondary"
                  onclick={() => void bridge.uninstallAsset(asset.id)}
                >
                  Uninstall
                </button>
              {/if}
            </div>
          </div>
        {/each}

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
</style>
