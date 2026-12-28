/**
 * Zero-dependency Svelte 5 Runes reactive i18n store for LyricsAnywhere Desktop.
 *
 * Supports Simplified Chinese (`zh-CN`), Japanese (`ja`), and English (`en`),
 * with `"system"` resolving against `navigator.languages` / `navigator.language`.
 * Keeps `document.documentElement.lang` synced so CJK/Japanese glyphs render cleanly.
 */

import type { AssetDescriptor, CoreError, ErrorCode } from "../types/core";
import type { UiLocalePreference } from "../types/desktop";
import { en, type MessageCatalog, type MessageKey } from "./locales/en";
import { ja } from "./locales/ja";
import { zhCN } from "./locales/zh-CN";

export type ResolvedLocale = "zh-CN" | "ja" | "en";

const CATALOGS: Record<ResolvedLocale, MessageCatalog> = {
  en,
  "zh-CN": zhCN,
  ja,
};

function detectSystemLocale(): ResolvedLocale {
  if (typeof navigator === "undefined") {
    return "en";
  }
  const candidates =
    navigator.languages && navigator.languages.length > 0
      ? navigator.languages
      : [navigator.language];

  for (const raw of candidates) {
    const lower = (raw ?? "").toLowerCase();
    if (lower.startsWith("zh")) return "zh-CN";
    if (lower.startsWith("ja")) return "ja";
    if (lower.startsWith("en")) return "en";
  }
  return "en";
}

export function resolveUiLocale(pref: UiLocalePreference): ResolvedLocale {
  if (pref === "zh-CN" || pref === "ja" || pref === "en") {
    return pref;
  }
  return detectSystemLocale();
}

function interpolate(
  template: string,
  params?: Record<string, string | number>,
): string {
  if (!params) return template;
  return template.replace(/\{(\w+)\}/g, (_match, key: string) => {
    const value = params[key];
    return value === undefined ? `{${key}}` : String(value);
  });
}

class I18nStore {
  preference = $state<UiLocalePreference>("system");
  resolvedLocale = $derived<ResolvedLocale>(resolveUiLocale(this.preference));
  catalog = $derived<MessageCatalog>(CATALOGS[this.resolvedLocale]);

  setPreference(pref: UiLocalePreference | undefined): void {
    const next: UiLocalePreference =
      pref === "zh-CN" || pref === "ja" || pref === "en" || pref === "system"
        ? pref
        : "system";
    this.preference = next;
    if (typeof document !== "undefined") {
      document.documentElement.lang = resolveUiLocale(next);
    }
  }

  t(key: MessageKey, params?: Record<string, string | number>): string {
    const template = this.catalog[key] ?? en[key] ?? key;
    return interpolate(template, params);
  }

  tError(err: CoreError | unknown): string {
    if (err && typeof err === "object" && "code" in err) {
      const coreErr = err as CoreError;
      const codeKey = `error.${coreErr.code as ErrorCode}` as MessageKey;
      const base =
        codeKey in this.catalog
          ? this.catalog[codeKey]
          : coreErr.message || this.t("error.INTERNAL_ERROR");
      return coreErr.detail ? `${base} — ${coreErr.detail}` : base;
    }
    return String(err);
  }

  tAssetName(asset: AssetDescriptor): string {
    const key = `asset.${asset.id}.name` as MessageKey;
    return key in this.catalog ? this.catalog[key] : asset.displayName;
  }

  tAssetDescription(asset: AssetDescriptor): string {
    const key = `asset.${asset.id}.desc` as MessageKey;
    return key in this.catalog ? this.catalog[key] : asset.description;
  }
}

export const i18n = new I18nStore();
export type { MessageKey };
