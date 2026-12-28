//! Large downloadable asset lifecycle manager (M4).
//!
//! Manages proxy-aware resumable downloads into `cache_dir/*.part`, SHA-256 verification,
//! atomic installation into `assets_dir`, local offline import, loaded-state tracking, and
//! Windows-safe unload-before-delete uninstallation.

pub mod manifest;

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use lyrics_types::{
    AssetDescriptor, AssetState, CoreError, CoreEvent, CoreResult, ErrorCode, StoragePaths,
};
use lzma_rust2::XzReader;
use reqwest::StatusCode;
use sha2::{Digest, Sha256};
use tar::Archive;
use tokio_util::sync::CancellationToken;

use crate::facade::CoreEventListener;
use crate::net::NetClient;

pub use self::manifest::{
    default_asset_manifests, AssetManifestEntry, ASSET_ID_JA_IPADIC, ASSET_ID_JA_UNIDIC,
};

/// Minimum interval between consecutive `AssetDownloadProgress` events to avoid flooding IPC.
const PROGRESS_EMIT_INTERVAL: Duration = Duration::from_millis(120);

/// Manages the lifecycle of large downloadable assets (e.g. Vibrato Japanese dictionaries).
pub struct AssetManager {
    paths: StoragePaths,
    net: NetClient,
    listener: Arc<dyn CoreEventListener>,
    manifests: RwLock<Vec<AssetManifestEntry>>,
    states: RwLock<HashMap<String, AssetState>>,
    active_downloads: RwLock<HashMap<String, CancellationToken>>,
}

impl AssetManager {
    /// Creates an [`AssetManager`] initialized with [`default_asset_manifests`].
    pub fn new(paths: StoragePaths, net: NetClient, listener: Arc<dyn CoreEventListener>) -> Self {
        Self::with_manifests(paths, net, listener, default_asset_manifests())
    }

    /// Creates an [`AssetManager`] with a custom manifest catalog (ideal for custom mirrors/tests).
    pub fn with_manifests(
        paths: StoragePaths,
        net: NetClient,
        listener: Arc<dyn CoreEventListener>,
        manifests: Vec<AssetManifestEntry>,
    ) -> Self {
        let mut initial_states = HashMap::new();
        for entry in &manifests {
            let state = probe_disk_state(&paths.assets_dir, &entry.filename);
            initial_states.insert(entry.id.clone(), state);
        }

        Self {
            paths,
            net,
            listener,
            manifests: RwLock::new(manifests),
            states: RwLock::new(initial_states),
            active_downloads: RwLock::new(HashMap::new()),
        }
    }

    /// Registers or replaces a manifest entry at runtime.
    pub fn register_manifest(&self, entry: AssetManifestEntry) -> CoreResult<()> {
        let state = probe_disk_state(&self.paths.assets_dir, &entry.filename);
        {
            let mut manifests = self.manifests.write().map_err(|_| {
                CoreError::new(ErrorCode::InternalError, "Asset manifest lock poisoned")
            })?;
            manifests.retain(|m| m.id != entry.id);
            manifests.push(entry.clone());
        }
        {
            let mut states = self.states.write().map_err(|_| {
                CoreError::new(ErrorCode::InternalError, "Asset state lock poisoned")
            })?;
            states.entry(entry.id).or_insert(state);
        }
        Ok(())
    }

    /// Lists all known manageable assets along with their live lifecycle state.
    pub fn list_assets(&self) -> CoreResult<Vec<AssetDescriptor>> {
        let manifests = self.manifests.read().map_err(|_| {
            CoreError::new(ErrorCode::InternalError, "Asset manifest lock poisoned")
        })?;
        let states = self
            .states
            .read()
            .map_err(|_| CoreError::new(ErrorCode::InternalError, "Asset state lock poisoned"))?;

        let mut list = Vec::with_capacity(manifests.len());
        for m in manifests.iter() {
            let state = states
                .get(&m.id)
                .cloned()
                .unwrap_or_else(|| probe_disk_state(&self.paths.assets_dir, &m.filename));
            list.push(AssetDescriptor {
                id: m.id.clone(),
                kind: m.kind,
                display_name: m.display_name.clone(),
                description: m.description.clone(),
                version: m.version.clone(),
                expected_bytes: m.expected_bytes,
                sha256: m.sha256.clone(),
                state,
            });
        }
        Ok(list)
    }

    /// Returns the filesystem path of an installed asset inside `assets_dir`, if present on disk.
    pub fn installed_asset_path(&self, asset_id: &str) -> CoreResult<Option<PathBuf>> {
        let entry = self.find_manifest(asset_id)?;
        let path = Path::new(&self.paths.assets_dir).join(&entry.filename);
        if path.is_file() {
            Ok(Some(path))
        } else {
            Ok(None)
        }
    }

    /// Updates the in-memory load status (`Loading` / `Loaded` / `Installed`) and emits an event.
    pub fn set_memory_state(&self, asset_id: &str, state: AssetState) -> CoreResult<()> {
        let _ = self.find_manifest(asset_id)?;
        self.transition_state(asset_id, state)
    }

    /// Downloads `asset_id` through [`NetClient`] (respecting active proxy config) into
    /// `{cache_dir}/{asset_id}.part`, verifies SHA-256, and atomically installs it into `assets_dir`.
    ///
    /// Supports HTTP `Range` resumption if a previous partial download file exists.
    pub async fn download_asset(
        &self,
        asset_id: &str,
        external_cancel: &CancellationToken,
    ) -> CoreResult<PathBuf> {
        let entry = self.find_manifest(asset_id)?;

        // Prepare per-asset child cancellation token so frontend can call `cancel_download(id)`.
        let asset_cancel = external_cancel.child_token();
        {
            let mut active = self.active_downloads.write().map_err(|_| {
                CoreError::new(
                    ErrorCode::InternalError,
                    "Active downloads registry lock poisoned",
                )
            })?;
            if let Some(prev) = active.insert(asset_id.to_string(), asset_cancel.clone()) {
                prev.cancel();
            }
        }

        let result = self.download_asset_inner(&entry, &asset_cancel).await;

        if let Ok(mut active) = self.active_downloads.write() {
            active.remove(asset_id);
        }

        match result {
            Ok(installed_path) => Ok(installed_path),
            Err(err) if err.code == ErrorCode::Cancelled => {
                // Restore disk-backed state cleanly when cancelled.
                let fallback = probe_disk_state(&self.paths.assets_dir, &entry.filename);
                let _ = self.transition_state(&entry.id, fallback);
                Err(err)
            }
            Err(err) => {
                let _ = self.transition_state(
                    &entry.id,
                    AssetState::Failed {
                        reason: err.message.clone(),
                    },
                );
                Err(err)
            }
        }
    }

    /// Cancels an in-flight download for `asset_id`, if any, and removes its temporary `.part` file.
    pub fn cancel_download(&self, asset_id: &str) -> CoreResult<bool> {
        let cancelled = {
            let mut active = self.active_downloads.write().map_err(|_| {
                CoreError::new(
                    ErrorCode::InternalError,
                    "Active downloads registry lock poisoned",
                )
            })?;
            if let Some(token) = active.remove(asset_id) {
                token.cancel();
                true
            } else {
                false
            }
        };

        let part_path = self.part_file_path(asset_id);
        if part_path.exists() {
            let _ = fs::remove_file(&part_path);
        }

        Ok(cancelled)
    }

    /// Imports an offline-downloaded local file for `asset_id`, verifies SHA-256 when configured,
    /// and atomically installs it into `assets_dir`.
    pub fn import_local_asset(
        &self,
        asset_id: &str,
        src_path: impl AsRef<Path>,
    ) -> CoreResult<PathBuf> {
        let entry = self.find_manifest(asset_id)?;
        let src_path = src_path.as_ref();

        if !src_path.is_file() {
            return Err(CoreError::new(
                ErrorCode::AssetError,
                "Source file for local asset import does not exist",
            ));
        }

        self.transition_state(asset_id, AssetState::Verifying)?;

        match self.import_local_asset_inner(&entry, src_path) {
            Ok((dest_path, installed_bytes)) => {
                self.transition_state(asset_id, AssetState::Installed { installed_bytes })?;
                Ok(dest_path)
            }
            Err(err) => {
                let _ = self.transition_state(
                    asset_id,
                    AssetState::Failed {
                        reason: err.message.clone(),
                    },
                );
                Err(err)
            }
        }
    }

    fn import_local_asset_inner(
        &self,
        entry: &AssetManifestEntry,
        src_path: &Path,
    ) -> CoreResult<(PathBuf, u64)> {
        if !entry.sha256.trim().is_empty() {
            verify_sha256(src_path, &entry.sha256)?;
        }

        fs::create_dir_all(&self.paths.assets_dir).map_err(|err| {
            CoreError::new(ErrorCode::StorageError, "Failed to create assets directory")
                .with_detail(err.to_string())
        })?;

        let dest_path = Path::new(&self.paths.assets_dir).join(&entry.filename);
        let staging_path =
            Path::new(&self.paths.assets_dir).join(format!("{}.tmp", entry.filename));

        if is_xz_archive(src_path) {
            if let Err(err) = extract_dictionary_from_tar_xz(src_path, &staging_path) {
                let _ = fs::remove_file(&staging_path);
                return Err(err);
            }
        } else if let Err(err) = fs::copy(src_path, &staging_path) {
            let _ = fs::remove_file(&staging_path);
            return Err(CoreError::new(
                ErrorCode::AssetError,
                "Failed to stage imported asset file",
            )
            .with_detail(err.to_string()));
        }

        if let Err(err) = atomic_move(&staging_path, &dest_path) {
            let _ = fs::remove_file(&staging_path);
            return Err(err);
        }

        let installed_bytes = fs::metadata(&dest_path).map(|m| m.len()).unwrap_or(0);
        Ok((dest_path, installed_bytes))
    }

    /// Safely uninstalls `asset_id` by invoking `unload_hook` FIRST to release any open file
    /// handles / RAM mappings (essential on Windows to prevent sharing violations), then removing
    /// the installed file from disk.
    pub fn uninstall_asset<F>(&self, asset_id: &str, unload_hook: F) -> CoreResult<()>
    where
        F: FnOnce(&str),
    {
        let entry = self.find_manifest(asset_id)?;

        // Abort any ongoing download first.
        let _ = self.cancel_download(asset_id);

        // Mandatory Windows-safe order: unload from memory / release file handles BEFORE deleting.
        unload_hook(asset_id);

        let dest_path = Path::new(&self.paths.assets_dir).join(&entry.filename);
        if dest_path.exists() {
            fs::remove_file(&dest_path).map_err(|err| {
                CoreError::new(
                    ErrorCode::AssetError,
                    "Failed to delete asset file from assets directory",
                )
                .with_detail(err.to_string())
            })?;
        }

        let part_path = self.part_file_path(asset_id);
        if part_path.exists() {
            let _ = fs::remove_file(&part_path);
        }

        self.transition_state(asset_id, AssetState::NotInstalled)?;
        Ok(())
    }

    async fn download_asset_inner(
        &self,
        entry: &AssetManifestEntry,
        cancel: &CancellationToken,
    ) -> CoreResult<PathBuf> {
        fs::create_dir_all(&self.paths.cache_dir).map_err(|err| {
            CoreError::new(ErrorCode::StorageError, "Failed to create cache directory")
                .with_detail(err.to_string())
        })?;
        fs::create_dir_all(&self.paths.assets_dir).map_err(|err| {
            CoreError::new(ErrorCode::StorageError, "Failed to create assets directory")
                .with_detail(err.to_string())
        })?;

        let part_path = self.part_file_path(&entry.id);
        let existing_bytes = fs::metadata(&part_path)
            .ok()
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .unwrap_or(0);

        let initial_total = if entry.expected_bytes > 0 {
            Some(entry.expected_bytes)
        } else {
            None
        };
        self.transition_state(
            &entry.id,
            AssetState::Downloading {
                downloaded_bytes: existing_bytes,
                total_bytes: initial_total,
            },
        )?;

        let url = entry.download_url.clone();
        let response = self
            .net
            .open_stream(cancel, |client| {
                let mut req = client.get(&url);
                if existing_bytes > 0 {
                    req = req.header(reqwest::header::RANGE, format!("bytes={existing_bytes}-"));
                }
                req
            })
            .await?;

        let status = response.status();
        let resuming = existing_bytes > 0 && status == StatusCode::PARTIAL_CONTENT;
        let mut downloaded_bytes: u64 = if resuming { existing_bytes } else { 0 };

        let content_len = response.content_length();
        let total_bytes = content_len
            .map(|len| if resuming { existing_bytes + len } else { len })
            .or(initial_total);

        let mut file = if resuming {
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(&part_path)
        } else {
            OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&part_path)
        }
        .map_err(|err| {
            CoreError::new(
                ErrorCode::StorageError,
                "Failed to open temporary asset download file",
            )
            .with_detail(err.to_string())
        })?;

        let started_at = Instant::now();
        let session_start_bytes = downloaded_bytes;
        let mut last_emit = Instant::now()
            .checked_sub(PROGRESS_EMIT_INTERVAL)
            .unwrap_or_else(Instant::now);

        let mut stream = response.bytes_stream();
        loop {
            let next_chunk = tokio::select! {
                biased;
                _ = cancel.cancelled() => {
                    drop(file);
                    let _ = fs::remove_file(&part_path);
                    return Err(CoreError::new(ErrorCode::Cancelled, "Asset download cancelled"));
                }
                chunk = stream.next() => chunk,
            };

            let Some(chunk_res) = next_chunk else {
                break;
            };

            let bytes = chunk_res.map_err(|err| {
                CoreError::retryable(
                    ErrorCode::NetworkError,
                    "Interrupted while streaming asset download",
                )
                .with_detail(err.to_string())
            })?;

            file.write_all(&bytes).map_err(|err| {
                CoreError::new(
                    ErrorCode::StorageError,
                    "Failed to write downloaded asset chunk to disk",
                )
                .with_detail(err.to_string())
            })?;

            downloaded_bytes = downloaded_bytes.saturating_add(bytes.len() as u64);

            if last_emit.elapsed() >= PROGRESS_EMIT_INTERVAL {
                let elapsed_secs = started_at.elapsed().as_secs_f64().max(0.001);
                let session_bytes = downloaded_bytes.saturating_sub(session_start_bytes);
                let speed_bps = (session_bytes as f64 / elapsed_secs).round() as u64;
                self.listener.on_event(CoreEvent::AssetDownloadProgress {
                    asset_id: entry.id.clone(),
                    downloaded_bytes,
                    total_bytes,
                    speed_bps,
                });
                last_emit = Instant::now();
            }
        }

        file.flush().map_err(|err| {
            CoreError::new(ErrorCode::StorageError, "Failed to flush downloaded asset")
                .with_detail(err.to_string())
        })?;
        drop(file);

        // Emit final 100% progress snapshot before verification.
        let elapsed_secs = started_at.elapsed().as_secs_f64().max(0.001);
        let session_bytes = downloaded_bytes.saturating_sub(session_start_bytes);
        let speed_bps = (session_bytes as f64 / elapsed_secs).round() as u64;
        self.listener.on_event(CoreEvent::AssetDownloadProgress {
            asset_id: entry.id.clone(),
            downloaded_bytes,
            total_bytes: Some(downloaded_bytes),
            speed_bps,
        });

        self.transition_state(&entry.id, AssetState::Verifying)?;

        if !entry.sha256.trim().is_empty() {
            if let Err(err) = verify_sha256(&part_path, &entry.sha256) {
                let _ = fs::remove_file(&part_path);
                return Err(err);
            }
        }

        let dest_path = Path::new(&self.paths.assets_dir).join(&entry.filename);
        if is_xz_archive(&part_path) {
            let extracted_tmp =
                Path::new(&self.paths.assets_dir).join(format!("{}.extract.tmp", entry.filename));
            let extract_res = extract_dictionary_from_tar_xz(&part_path, &extracted_tmp);
            let _ = fs::remove_file(&part_path);
            if let Err(err) = extract_res {
                let _ = fs::remove_file(&extracted_tmp);
                return Err(err);
            }
            if let Err(err) = atomic_move(&extracted_tmp, &dest_path) {
                let _ = fs::remove_file(&extracted_tmp);
                return Err(err);
            }
        } else {
            atomic_move(&part_path, &dest_path)?;
        }

        let installed_bytes = fs::metadata(&dest_path)
            .map(|m| m.len())
            .unwrap_or(downloaded_bytes);
        self.transition_state(&entry.id, AssetState::Installed { installed_bytes })?;

        Ok(dest_path)
    }

    fn find_manifest(&self, asset_id: &str) -> CoreResult<AssetManifestEntry> {
        let manifests = self.manifests.read().map_err(|_| {
            CoreError::new(ErrorCode::InternalError, "Asset manifest lock poisoned")
        })?;
        manifests
            .iter()
            .find(|m| m.id == asset_id)
            .cloned()
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::AssetError,
                    format!("Unknown asset identifier '{asset_id}'"),
                )
            })
    }

    fn part_file_path(&self, asset_id: &str) -> PathBuf {
        Path::new(&self.paths.cache_dir).join(format!("{asset_id}.part"))
    }

    fn transition_state(&self, asset_id: &str, state: AssetState) -> CoreResult<()> {
        {
            let mut states = self.states.write().map_err(|_| {
                CoreError::new(ErrorCode::InternalError, "Asset state lock poisoned")
            })?;
            states.insert(asset_id.to_string(), state.clone());
        }
        self.listener.on_event(CoreEvent::AssetStateChanged {
            asset_id: asset_id.to_string(),
            state,
        });
        Ok(())
    }
}

fn probe_disk_state(assets_dir: &str, filename: &str) -> AssetState {
    let path = Path::new(assets_dir).join(filename);
    match fs::metadata(&path) {
        Ok(meta) if meta.is_file() => AssetState::Installed {
            installed_bytes: meta.len(),
        },
        _ => AssetState::NotInstalled,
    }
}

/// Computes the lowercase hex SHA-256 digest of a file on disk using streaming reads.
pub fn compute_file_sha256(path: &Path) -> CoreResult<String> {
    let mut file = File::open(path).map_err(|err| {
        CoreError::new(
            ErrorCode::AssetError,
            "Failed to open asset for SHA-256 verification",
        )
        .with_detail(err.to_string())
    })?;

    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|err| {
            CoreError::new(
                ErrorCode::AssetError,
                "Failed to read asset during SHA-256 verification",
            )
            .with_detail(err.to_string())
        })?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }

    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Ok(hex)
}

fn verify_sha256(path: &Path, expected_hex: &str) -> CoreResult<()> {
    let actual = compute_file_sha256(path)?;
    let expected = expected_hex.trim().to_lowercase();
    if actual != expected {
        return Err(CoreError::new(
            ErrorCode::AssetError,
            "Downloaded asset failed SHA-256 checksum verification",
        )
        .with_detail(format!("expected {expected}, got {actual}")));
    }
    Ok(())
}

/// XZ stream header magic bytes (`\xFD7zXZ\x00`).
const XZ_MAGIC: [u8; 6] = [0xFD, 0x37, 0x7A, 0x58, 0x5A, 0x00];

/// Returns `true` when `path` begins with an XZ container magic header (e.g. Vibrato `.tar.xz` releases).
pub(crate) fn is_xz_archive(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 6];
    matches!(file.read_exact(&mut magic), Ok(()) if magic == XZ_MAGIC)
}

/// Extracts the inner Vibrato dictionary file (`*.dic.zst` or `*.dic`) from a `.tar.xz` archive
/// into `dest_path` using pure-Rust streaming decompression.
pub(crate) fn extract_dictionary_from_tar_xz(
    archive_path: &Path,
    dest_path: &Path,
) -> CoreResult<u64> {
    let file = File::open(archive_path).map_err(|err| {
        CoreError::new(
            ErrorCode::AssetError,
            "Failed to open downloaded .tar.xz dictionary archive",
        )
        .with_detail(err.to_string())
    })?;

    let buffered = BufReader::with_capacity(256 * 1024, file);
    let xz_reader = XzReader::new(buffered, true);
    let mut archive = Archive::new(xz_reader);

    let entries = archive.entries().map_err(|err| {
        CoreError::new(
            ErrorCode::AssetError,
            "Failed to read entries from .tar.xz dictionary archive",
        )
        .with_detail(err.to_string())
    })?;

    for entry_res in entries {
        let mut entry = entry_res.map_err(|err| {
            CoreError::new(
                ErrorCode::AssetError,
                "Corrupted tar entry inside .tar.xz dictionary archive",
            )
            .with_detail(err.to_string())
        })?;

        if !entry.header().entry_type().is_file() {
            continue;
        }

        let entry_path = entry
            .path()
            .map(|p| p.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();

        if entry_path.ends_with(".dic.zst") || entry_path.ends_with(".dic") {
            let mut out = File::create(dest_path).map_err(|err| {
                CoreError::new(
                    ErrorCode::StorageError,
                    "Failed to create extracted dictionary file",
                )
                .with_detail(err.to_string())
            })?;
            let written = std::io::copy(&mut entry, &mut out).map_err(|err| {
                CoreError::new(
                    ErrorCode::AssetError,
                    "Failed to extract dictionary payload from .tar.xz archive",
                )
                .with_detail(err.to_string())
            })?;
            out.flush().map_err(|err| {
                CoreError::new(
                    ErrorCode::StorageError,
                    "Failed to flush extracted dictionary file",
                )
                .with_detail(err.to_string())
            })?;
            return Ok(written);
        }
    }

    Err(CoreError::new(
        ErrorCode::AssetError,
        "No Vibrato dictionary (*.dic.zst or *.dic) found inside .tar.xz archive",
    ))
}

/// Atomically moves `src` to `dst`, falling back to copy + remove across mount points.
pub(crate) fn atomic_move(src: &Path, dst: &Path) -> CoreResult<()> {
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }

    fs::copy(src, dst).map_err(|err| {
        CoreError::new(
            ErrorCode::StorageError,
            "Failed to move verified asset into assets_dir",
        )
        .with_detail(err.to_string())
    })?;
    let _ = fs::remove_file(src);
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    use lyrics_types::{AssetKind, NetConfig, ProxyConfig};
    use tempfile::tempdir;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    struct TestListener {
        events: Mutex<Vec<CoreEvent>>,
    }

    impl TestListener {
        fn new() -> Self {
            Self {
                events: Mutex::new(Vec::new()),
            }
        }
    }

    impl CoreEventListener for TestListener {
        fn on_event(&self, event: CoreEvent) {
            if let Ok(mut guard) = self.events.lock() {
                guard.push(event);
            }
        }
    }

    fn make_paths(base: &Path) -> StoragePaths {
        StoragePaths {
            cache_dir: base.join("cache").to_string_lossy().to_string(),
            data_dir: base.join("data").to_string_lossy().to_string(),
            assets_dir: base.join("assets").to_string_lossy().to_string(),
        }
    }

    async fn spawn_range_asset_server(payload: Vec<u8>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind asset mock server");
        let addr = listener.local_addr().expect("addr");
        let data = Arc::new(payload);

        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let d = data.clone();
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);

                    let range_start = req
                        .lines()
                        .find(|l| l.to_ascii_lowercase().starts_with("range: bytes="))
                        .and_then(|l| l.split('=').nth(1))
                        .and_then(|v| v.split('-').next())
                        .and_then(|num| num.trim().parse::<usize>().ok());

                    if let Some(start) = range_start.filter(|&s| s < d.len()) {
                        let slice = &d[start..];
                        let header = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nConnection: close\r\n\r\n",
                            slice.len(),
                            start,
                            d.len() - 1,
                            d.len()
                        );
                        let _ = socket.write_all(header.as_bytes()).await;
                        let _ = socket.write_all(slice).await;
                    } else {
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            d.len()
                        );
                        let _ = socket.write_all(header.as_bytes()).await;
                        let _ = socket.write_all(&d).await;
                    }
                    let _ = socket.shutdown().await;
                });
            }
        });

        format!("http://{addr}/dict.dic.zst")
    }

    #[tokio::test]
    async fn downloads_resumes_verifies_sha256_and_uninstalls_after_unload_hook() {
        let dir = tempdir().expect("tempdir");
        let paths = make_paths(dir.path());
        fs::create_dir_all(&paths.cache_dir).expect("cache dir");
        fs::create_dir_all(&paths.assets_dir).expect("assets dir");

        let payload = b"LyricsAnywhere-Mock-Japanese-Dictionary-Payload-1234567890".to_vec();
        let expected_sha = {
            let tmp = dir.path().join("ref.bin");
            fs::write(&tmp, &payload).expect("write ref");
            compute_file_sha256(&tmp).expect("hash ref")
        };

        // Pre-seed first 15 bytes in .part file to test HTTP 206 resumption!
        let part_path = Path::new(&paths.cache_dir).join("test-dict.part");
        fs::write(&part_path, &payload[..15]).expect("seed partial file");

        let url = spawn_range_asset_server(payload.clone()).await;
        let manifest = AssetManifestEntry {
            id: "test-dict".to_string(),
            kind: AssetKind::JapaneseDictionary,
            display_name: "Test Dict".to_string(),
            description: "Unit test dictionary".to_string(),
            version: "1.0.0".to_string(),
            filename: "test-dict.dic.zst".to_string(),
            download_url: url,
            expected_bytes: payload.len() as u64,
            sha256: expected_sha,
        };

        let net = NetClient::new(NetConfig {
            proxy: ProxyConfig::Direct,
            ..NetConfig::default()
        })
        .expect("net");
        let listener = Arc::new(TestListener::new());
        let mgr =
            AssetManager::with_manifests(paths.clone(), net, listener.clone(), vec![manifest]);

        let cancel = CancellationToken::new();
        let installed = mgr
            .download_asset("test-dict", &cancel)
            .await
            .expect("resumable download + sha256 verification should succeed");
        assert!(installed.is_file());
        assert_eq!(fs::read(&installed).expect("read installed"), payload);
        assert!(!part_path.exists());

        // Simulate loaded state, then verify unload_hook runs BEFORE file deletion.
        mgr.set_memory_state(
            "test-dict",
            AssetState::Loaded {
                installed_bytes: payload.len() as u64,
            },
        )
        .expect("mark loaded");

        let unloaded_before_delete = Arc::new(AtomicBool::new(false));
        let flag = unloaded_before_delete.clone();
        let installed_clone = installed.clone();
        mgr.uninstall_asset("test-dict", move |id| {
            assert_eq!(id, "test-dict");
            // File must STILL exist at the moment unload_hook runs (proving strict ordering!).
            assert!(installed_clone.exists());
            flag.store(true, Ordering::SeqCst);
        })
        .expect("uninstall should succeed");

        assert!(unloaded_before_delete.load(Ordering::SeqCst));
        assert!(!installed.exists());

        let assets = mgr.list_assets().expect("list assets");
        assert_eq!(assets[0].state, AssetState::NotInstalled);
    }

    #[tokio::test]
    async fn rejects_corrupted_sha256_and_supports_local_import() {
        let dir = tempdir().expect("tempdir");
        let paths = make_paths(dir.path());
        let payload = b"corrupted-bytes".to_vec();
        let url = spawn_range_asset_server(payload).await;

        let valid_local = dir.path().join("good-local.dic.zst");
        let valid_bytes = b"authentic-offline-dict".to_vec();
        fs::write(&valid_local, &valid_bytes).expect("write local file");
        let valid_sha = compute_file_sha256(&valid_local).expect("hash local");

        let manifest = AssetManifestEntry {
            id: "checked-dict".to_string(),
            kind: AssetKind::JapaneseDictionary,
            display_name: "Checked Dict".to_string(),
            description: "SHA-256 test".to_string(),
            version: "1.0.0".to_string(),
            filename: "checked.dic.zst".to_string(),
            download_url: url,
            expected_bytes: valid_bytes.len() as u64,
            sha256: valid_sha,
        };

        let net = NetClient::new(NetConfig {
            proxy: ProxyConfig::Direct,
            ..NetConfig::default()
        })
        .expect("net");
        let listener = Arc::new(TestListener::new());
        let mgr = AssetManager::with_manifests(paths, net, listener, vec![manifest]);

        // Remote download has mismatched bytes -> must fail with AssetError and not install.
        let err = mgr
            .download_asset("checked-dict", &CancellationToken::new())
            .await
            .expect_err("checksum mismatch must fail");
        assert_eq!(err.code, ErrorCode::AssetError);
        assert!(mgr
            .installed_asset_path("checked-dict")
            .expect("probe")
            .is_none());

        // Local import of authentic file succeeds and transitions to Installed.
        let imported = mgr
            .import_local_asset("checked-dict", &valid_local)
            .expect("valid local import should succeed");
        assert_eq!(fs::read(&imported).expect("read imported"), valid_bytes);
    }

    #[test]
    fn local_import_failure_transitions_out_of_verifying_to_failed() {
        let dir = tempdir().expect("tempdir");
        let paths = make_paths(dir.path());

        let valid_local = dir.path().join("valid.dic.zst");
        let valid_bytes = b"authentic-dictionary-bytes".to_vec();
        fs::write(&valid_local, &valid_bytes).expect("write valid file");
        let valid_sha = compute_file_sha256(&valid_local).expect("hash valid");

        let bad_local = dir.path().join("tampered.dic.zst");
        fs::write(&bad_local, b"corrupted-local-bytes").expect("write bad file");

        let manifest = AssetManifestEntry {
            id: "strict-local".to_string(),
            kind: AssetKind::JapaneseDictionary,
            display_name: "Strict Local".to_string(),
            description: "Local import failure recovery test".to_string(),
            version: "1.0.0".to_string(),
            filename: "strict-local.dic.zst".to_string(),
            download_url: "http://127.0.0.1:1/unused".to_string(),
            expected_bytes: valid_bytes.len() as u64,
            sha256: valid_sha,
        };

        let net = NetClient::new(NetConfig {
            proxy: ProxyConfig::Direct,
            ..NetConfig::default()
        })
        .expect("net");
        let listener = Arc::new(TestListener::new());
        let mgr = AssetManager::with_manifests(paths, net, listener.clone(), vec![manifest]);

        // Missing file must fail without leaving NotInstalled state.
        let missing_err = mgr
            .import_local_asset("strict-local", dir.path().join("missing.dic"))
            .expect_err("missing source must fail");
        assert_eq!(missing_err.code, ErrorCode::AssetError);
        assert_eq!(
            mgr.list_assets().expect("list")[0].state,
            AssetState::NotInstalled
        );

        // SHA-256 mismatch must fail and transition Verifying -> Failed (never stuck in Verifying).
        let sha_err = mgr
            .import_local_asset("strict-local", &bad_local)
            .expect_err("corrupted local file must fail");
        assert_eq!(sha_err.code, ErrorCode::AssetError);
        assert!(matches!(
            mgr.list_assets().expect("list")[0].state,
            AssetState::Failed { .. }
        ));

        // Retrying with a valid local file recovers cleanly to Installed.
        let installed = mgr
            .import_local_asset("strict-local", &valid_local)
            .expect("retry with valid local file must succeed");
        assert_eq!(fs::read(&installed).expect("read"), valid_bytes);
        assert_eq!(
            mgr.list_assets().expect("list")[0].state,
            AssetState::Installed {
                installed_bytes: valid_bytes.len() as u64
            }
        );

        // Verify emitted state sequence includes Verifying -> Failed -> Verifying -> Installed.
        let events = listener.events.lock().expect("lock events");
        assert_eq!(events.len(), 4);
        assert!(matches!(
            events[0],
            CoreEvent::AssetStateChanged {
                state: AssetState::Verifying,
                ..
            }
        ));
        assert!(matches!(
            events[1],
            CoreEvent::AssetStateChanged {
                state: AssetState::Failed { .. },
                ..
            }
        ));
        assert!(matches!(
            events[2],
            CoreEvent::AssetStateChanged {
                state: AssetState::Verifying,
                ..
            }
        ));
        assert!(matches!(
            events[3],
            CoreEvent::AssetStateChanged {
                state: AssetState::Installed { .. },
                ..
            }
        ));
    }
}
