// Preferences UI for LyricsAnywhere Overlay Helper (GNOME Shell 46–50 / libadwaita).

import Adw from 'gi://Adw';
import Gio from 'gi://Gio';
import {ExtensionPreferences} from 'resource:///org/gnome/Shell/Extensions/js/extensions/prefs.js';

export default class LyricsAnywhereOverlayPreferences extends ExtensionPreferences {
    fillPreferencesWindow(window) {
        const settings = this.getSettings();

        const page = new Adw.PreferencesPage({
            title: 'Overlay Behavior',
            icon_name: 'preferences-desktop-display-symbolic',
        });
        window.add(page);

        const group = new Adw.PreferencesGroup({
            title: 'LyricsAnywhere Overlay Window',
            description:
                'Controls how GNOME Mutter positions the floating LyricsAnywhere Overlay window under Wayland.',
        });
        page.add(group);

        const keepAboveRow = new Adw.SwitchRow({
            title: 'Always keep overlay on top',
            subtitle: 'Automatically float the lyrics overlay above other application windows.',
        });
        settings.bind('keep-above', keepAboveRow, 'active', Gio.SettingsBindFlags.DEFAULT);
        group.add(keepAboveRow);

        const allWorkspacesRow = new Adw.SwitchRow({
            title: 'Show overlay on all workspaces',
            subtitle: 'Keep the floating lyrics overlay visible when switching between GNOME workspaces.',
        });
        settings.bind(
            'keep-on-all-workspaces',
            allWorkspacesRow,
            'active',
            Gio.SettingsBindFlags.DEFAULT,
        );
        group.add(allWorkspacesRow);
    }
}
