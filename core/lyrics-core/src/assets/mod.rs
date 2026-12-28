//! Large downloadable asset lifecycle manager (M4).
//!
//! Handles proxy-aware download, SHA-256 verification, atomic install into `assets_dir`,
//! hot load/unload for memory management, and Windows-safe unload-before-delete uninstall.
