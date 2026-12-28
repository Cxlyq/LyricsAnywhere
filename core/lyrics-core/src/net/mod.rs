//! Unified outbound HTTP transport and hot-reloadable proxy layer (M1).
//!
//! All outbound network calls across `lyrics`, `assets`, `translator`, and `llm`
//! must flow through this module.
