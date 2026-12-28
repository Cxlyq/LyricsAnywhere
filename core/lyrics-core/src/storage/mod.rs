//! Dual SQLite storage layer (`cache.db` + `userdata.db`) using injected `StoragePaths` (M1).
//!
//! `cache.db` lives in `cache_dir` and auto-rebuilds transparently if externally cleared
//! (e.g. Android "Clear Cache"). `userdata.db` lives in `data_dir` and preserves user data.
