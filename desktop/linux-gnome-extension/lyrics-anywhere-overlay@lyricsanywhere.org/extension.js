// LyricsAnywhere Overlay Helper — minimal GNOME Shell 46–50 companion extension.
//
// Grants true always-on-top (`make_above`) and optional all-workspace pinning (`stick`)
// exclusively to the LyricsAnywhere Overlay window under GNOME Wayland, where Mutter
// prevents normal Wayland clients from setting topmost state themselves.

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const OVERLAY_WINDOW_TITLE = 'LyricsAnywhere Overlay';
const KEY_KEEP_ABOVE = 'keep-above';
const KEY_KEEP_ON_ALL_WORKSPACES = 'keep-on-all-workspaces';

/**
 * Returns true only for the LyricsAnywhere floating overlay window.
 * Matches both title and WM class so the main Settings window and unrelated apps are untouched.
 */
function isLyricsOverlayWindow(metaWindow) {
    if (!metaWindow)
        return false;

    const title = (metaWindow.get_title() ?? '').trim();
    if (title !== OVERLAY_WINDOW_TITLE)
        return false;

    const wmClass = (metaWindow.get_wm_class() ?? '').toLowerCase();
    const wmInstance = (metaWindow.get_wm_class_instance() ?? '').toLowerCase();
    return (
        wmClass.includes('lyrics-anywhere') ||
        wmClass.includes('lyricsanywhere') ||
        wmInstance.includes('lyrics-anywhere') ||
        wmInstance.includes('lyricsanywhere')
    );
}

export default class LyricsAnywhereOverlayExtension extends Extension {
    enable() {
        this._settings = this.getSettings();
        this._windowSignals = new Map();
        this._managedWindows = new Set();

        this._displayCreatedId = global.display.connect(
            'window-created',
            (_display, metaWindow) => {
                this._trackWindow(metaWindow);
                this._syncWindow(metaWindow);
            },
        );

        this._wmMapId = global.window_manager.connect(
            'map',
            (_wm, actor) => {
                const metaWindow = actor?.meta_window;
                if (metaWindow) {
                    this._trackWindow(metaWindow);
                    this._syncWindow(metaWindow);
                }
            },
        );

        this._settingsAboveId = this._settings.connect(
            `changed::${KEY_KEEP_ABOVE}`,
            () => this._syncAllWindows(),
        );
        this._settingsStickyId = this._settings.connect(
            `changed::${KEY_KEEP_ON_ALL_WORKSPACES}`,
            () => this._syncAllWindows(),
        );

        for (const actor of global.get_window_actors()) {
            const metaWindow = actor?.meta_window;
            if (metaWindow) {
                this._trackWindow(metaWindow);
                this._syncWindow(metaWindow);
            }
        }
    }

    disable() {
        if (this._displayCreatedId) {
            global.display.disconnect(this._displayCreatedId);
            this._displayCreatedId = 0;
        }
        if (this._wmMapId) {
            global.window_manager.disconnect(this._wmMapId);
            this._wmMapId = 0;
        }
        if (this._settings) {
            if (this._settingsAboveId) {
                this._settings.disconnect(this._settingsAboveId);
                this._settingsAboveId = 0;
            }
            if (this._settingsStickyId) {
                this._settings.disconnect(this._settingsStickyId);
                this._settingsStickyId = 0;
            }
        }

        for (const [metaWindow, signalIds] of this._windowSignals.entries()) {
            for (const id of signalIds)
                metaWindow.disconnect(id);
        }
        this._windowSignals.clear();

        for (const metaWindow of this._managedWindows) {
            if (metaWindow.is_above?.())
                metaWindow.unmake_above();
            if (metaWindow.is_on_all_workspaces?.())
                metaWindow.unstick();
        }
        this._managedWindows.clear();
        this._settings = null;
    }

    _trackWindow(metaWindow) {
        if (this._windowSignals.has(metaWindow))
            return;

        const titleId = metaWindow.connect('notify::title', () => {
            this._syncWindow(metaWindow);
        });
        const classId = metaWindow.connect('notify::wm-class', () => {
            this._syncWindow(metaWindow);
        });
        const unmanagedId = metaWindow.connect('unmanaged', () => {
            this._untrackWindow(metaWindow);
        });

        this._windowSignals.set(metaWindow, [titleId, classId, unmanagedId]);
    }

    _untrackWindow(metaWindow) {
        const signalIds = this._windowSignals.get(metaWindow);
        if (signalIds) {
            for (const id of signalIds)
                metaWindow.disconnect(id);
            this._windowSignals.delete(metaWindow);
        }
        this._managedWindows.delete(metaWindow);
    }

    _syncAllWindows() {
        for (const actor of global.get_window_actors()) {
            const metaWindow = actor?.meta_window;
            if (metaWindow)
                this._syncWindow(metaWindow);
        }
    }

    _syncWindow(metaWindow) {
        if (!this._settings)
            return;

        if (!isLyricsOverlayWindow(metaWindow)) {
            this._managedWindows.delete(metaWindow);
            return;
        }

        this._managedWindows.add(metaWindow);

        const keepAbove = this._settings.get_boolean(KEY_KEEP_ABOVE);
        const keepOnAllWorkspaces = this._settings.get_boolean(KEY_KEEP_ON_ALL_WORKSPACES);

        if (keepAbove) {
            if (!metaWindow.is_above?.())
                metaWindow.make_above();
        } else if (metaWindow.is_above?.()) {
            metaWindow.unmake_above();
        }

        if (keepOnAllWorkspaces) {
            if (!metaWindow.is_on_all_workspaces?.())
                metaWindow.stick();
        } else if (metaWindow.is_on_all_workspaces?.()) {
            metaWindow.unstick();
        }
    }
}
