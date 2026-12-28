/**
 * Svelte 5 Runes state store for manageable large assets (dictionaries) and storage stats.
 */

import type {
  AssetDescriptor,
  CoreEvent,
  StorageStats,
} from "../types/core";

export interface DownloadProgressInfo {
  downloadedBytes: number;
  totalBytes?: number;
  speedBps: number;
}

class AssetsStore {
  items = $state<AssetDescriptor[]>([]);
  storageStats = $state<StorageStats>({
    cacheBytes: 0,
    userdataBytes: 0,
    assetsBytes: 0,
  });
  progressById = $state<Record<string, DownloadProgressInfo>>({});

  setAssets(list: AssetDescriptor[]): void {
    this.items = list;
  }

  setStorageStats(stats: StorageStats): void {
    this.storageStats = stats;
  }

  handleCoreEvent(evt: CoreEvent): void {
    if (evt.event === "assetStateChanged") {
      this.items = this.items.map((item) =>
        item.id === evt.payload.assetId
          ? { ...item, state: evt.payload.state }
          : item,
      );
      if (evt.payload.state.status !== "downloading") {
        const next = { ...this.progressById };
        delete next[evt.payload.assetId];
        this.progressById = next;
      }
      return;
    }

    if (evt.event === "assetDownloadProgress") {
      this.progressById = {
        ...this.progressById,
        [evt.payload.assetId]: {
          downloadedBytes: evt.payload.downloadedBytes,
          totalBytes: evt.payload.totalBytes,
          speedBps: evt.payload.speedBps,
        },
      };
    }
  }
}

export const assetsStore = new AssetsStore();
