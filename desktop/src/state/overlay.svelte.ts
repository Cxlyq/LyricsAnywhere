/**
 * Svelte 5 Runes state store for desktop overlay window state, capabilities, and UI settings.
 */

import {
  DEFAULT_UI_SETTINGS,
  type DesktopBootstrapState,
  type DesktopCapabilities,
  type DesktopEvent,
  type DesktopUiSettings,
  type OverlayWindowState,
} from "../types/desktop";

class OverlayStore {
  capabilities = $state<DesktopCapabilities>({
    platform: "windows",
    supportsClickThrough: true,
    supportsGlobalHotkeys: true,
    supportsSystemTray: true,
  });

  windowState = $state<OverlayWindowState>({
    visible: true,
    locked: false,
    alwaysOnTop: true,
  });

  uiSettings = $state<DesktopUiSettings>({ ...DEFAULT_UI_SETTINGS });

  hydrate(state: DesktopBootstrapState): void {
    this.capabilities = { ...state.capabilities };
    this.windowState = { ...state.overlay };
    this.uiSettings = { ...state.uiSettings };
  }

  handleDesktopEvent(evt: DesktopEvent): void {
    if (evt.event === "overlayStateChanged") {
      this.windowState = { ...evt.payload };
    } else if (evt.event === "uiSettingsChanged") {
      this.uiSettings = { ...evt.payload };
    }
  }
}

export const overlayStore = new OverlayStore();
