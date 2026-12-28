//! Unified outbound HTTP transport and hot-reloadable proxy layer (M1).
//!
//! Every outbound network call across `lyrics`, `assets`, `translator`, and `llm`
//! must flow through [`NetClient`] so proxy configuration, timeouts, retries, and
//! cancellation semantics stay consistent across all platforms.

mod proxy;

use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use lyrics_types::{CoreError, CoreResult, ErrorCode, NetConfig, ProxyConfig};
use reqwest::{Client, RequestBuilder, Response, StatusCode};
use serde::de::DeserializeOwned;
use serde::Serialize;
use tokio_util::sync::CancellationToken;

use self::proxy::{build_http_client, validate_http_url};

/// Base backoff duration for the first retry attempt.
const BASE_RETRY_DELAY_MS: u64 = 250;
/// Upper bound for automatic exponential backoff or `Retry-After` waits.
const MAX_RETRY_DELAY_MS: u64 = 5_000;

struct NetState {
    config: NetConfig,
    client: Client,
}

/// Centralized, thread-safe HTTP transport supporting live proxy hot-reloading,
/// exponential backoff retries, and cancellation tokens.
#[derive(Clone)]
pub struct NetClient {
    inner: Arc<RwLock<NetState>>,
}

impl NetClient {
    /// Creates a new [`NetClient`] after validating `config`.
    pub fn new(config: NetConfig) -> CoreResult<Self> {
        let client = build_http_client(&config)?;
        Ok(Self {
            inner: Arc::new(RwLock::new(NetState { config, client })),
        })
    }

    /// Atomically hot-reloads the network and proxy configuration.
    ///
    /// If the new configuration fails validation or client construction, the
    /// previously active client remains untouched.
    pub fn update_config(&self, config: NetConfig) -> CoreResult<()> {
        let client = build_http_client(&config)?;
        let mut guard = self.inner.write().map_err(|_| {
            CoreError::new(ErrorCode::InternalError, "Network client lock poisoned")
        })?;
        guard.config = config;
        guard.client = client;
        Ok(())
    }

    /// Returns a cloned snapshot of the currently active [`NetConfig`].
    pub fn config(&self) -> CoreResult<NetConfig> {
        let guard = self.inner.read().map_err(|_| {
            CoreError::new(ErrorCode::InternalError, "Network client lock poisoned")
        })?;
        Ok(guard.config.clone())
    }

    /// Returns a cheap cloned snapshot of `(reqwest::Client, NetConfig)` for callers.
    fn snapshot(&self) -> CoreResult<(Client, NetConfig)> {
        let guard = self.inner.read().map_err(|_| {
            CoreError::new(ErrorCode::InternalError, "Network client lock poisoned")
        })?;
        Ok((guard.client.clone(), guard.config.clone()))
    }

    /// Sends a unary request built by `build_req` with timeout, retry backoff, and cancellation.
    ///
    /// Returns the raw [`Response`] once a `2xx` status is received. Non-`2xx` statuses are
    /// mapped to structured [`CoreError`] values (retrying `429` and `5xx` up to `max_retries`).
    pub async fn execute_with_retry<F>(
        &self,
        cancel: &CancellationToken,
        build_req: F,
    ) -> CoreResult<Response>
    where
        F: Fn(&Client) -> RequestBuilder,
    {
        self.send_inner(cancel, true, build_req).await
    }

    /// Opens a streaming HTTP response (e.g. large asset download or LLM SSE stream).
    ///
    /// Applies `request_timeout_ms` to waiting for the initial response headers while leaving
    /// the subsequent body stream free of a hard total-transfer cutoff.
    pub async fn open_stream<F>(
        &self,
        cancel: &CancellationToken,
        build_req: F,
    ) -> CoreResult<Response>
    where
        F: Fn(&Client) -> RequestBuilder,
    {
        self.send_inner(cancel, false, build_req).await
    }

    /// Performs an HTTP GET and returns the UTF-8 response body as a [`String`].
    pub async fn get_text(&self, url: &str, cancel: &CancellationToken) -> CoreResult<String> {
        let response = self
            .execute_with_retry(cancel, |client| client.get(url))
            .await?;
        read_text_with_cancel(response, cancel).await
    }

    /// Performs an HTTP GET and deserializes the JSON response body.
    pub async fn get_json<T: DeserializeOwned>(
        &self,
        url: &str,
        cancel: &CancellationToken,
    ) -> CoreResult<T> {
        let response = self
            .execute_with_retry(cancel, |client| client.get(url))
            .await?;
        let text = read_text_with_cancel(response, cancel).await?;
        serde_json::from_str(&text).map_err(|err| {
            CoreError::new(
                ErrorCode::ProviderError,
                "Failed to decode JSON response from upstream provider",
            )
            .with_detail(err.to_string())
        })
    }

    /// Performs an HTTP GET and deserializes JSON, returning `Ok(None)` cleanly on HTTP `404`.
    pub async fn get_json_optional<T: DeserializeOwned>(
        &self,
        url: &str,
        cancel: &CancellationToken,
    ) -> CoreResult<Option<T>> {
        let Some(response) = self
            .send_inner_optional(cancel, true, true, |client| client.get(url))
            .await?
        else {
            return Ok(None);
        };
        let text = read_text_with_cancel(response, cancel).await?;
        serde_json::from_str(&text).map(Some).map_err(|err| {
            CoreError::new(
                ErrorCode::ProviderError,
                "Failed to decode JSON response from upstream provider",
            )
            .with_detail(err.to_string())
        })
    }

    /// Performs an HTTP POST with a JSON body and deserializes the JSON response.
    pub async fn post_json<B: Serialize, T: DeserializeOwned>(
        &self,
        url: &str,
        body: &B,
        cancel: &CancellationToken,
    ) -> CoreResult<T> {
        let payload = serde_json::to_vec(body).map_err(|err| {
            CoreError::new(
                ErrorCode::InvalidConfig,
                "Failed to serialize outbound JSON payload",
            )
            .with_detail(err.to_string())
        })?;

        let response = self
            .execute_with_retry(cancel, |client| {
                client
                    .post(url)
                    .header(reqwest::header::CONTENT_TYPE, "application/json")
                    .body(payload.clone())
            })
            .await?;

        let text = read_text_with_cancel(response, cancel).await?;
        serde_json::from_str(&text).map_err(|err| {
            CoreError::new(
                ErrorCode::ProviderError,
                "Failed to decode JSON response from upstream provider",
            )
            .with_detail(err.to_string())
        })
    }

    /// Probes connectivity to `target_url` through the active proxy and returns latency in ms.
    ///
    /// Uses `HEAD` first and transparently falls back to `GET` if the server rejects `HEAD`
    /// with `405 Method Not Allowed`.
    pub async fn test_connectivity(
        &self,
        target_url: &str,
        cancel: &CancellationToken,
    ) -> CoreResult<u64> {
        let validated = validate_http_url(target_url)?;
        let (client, config) = self.snapshot()?;
        let timeout = Duration::from_millis(config.request_timeout_ms);
        let has_custom_proxy = matches!(config.proxy, ProxyConfig::Custom { .. });

        let start = Instant::now();
        let req = client.head(validated.as_str()).timeout(timeout);
        let resp = send_once_with_cancel(req, cancel, has_custom_proxy).await?;

        if resp.status() == StatusCode::METHOD_NOT_ALLOWED {
            let get_req = client.get(validated.as_str()).timeout(timeout);
            let get_resp = send_once_with_cancel(get_req, cancel, has_custom_proxy).await?;
            check_status(get_resp)?;
        } else {
            check_status(resp)?;
        }

        let elapsed_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
        Ok(elapsed_ms)
    }

    async fn send_inner<F>(
        &self,
        cancel: &CancellationToken,
        apply_total_timeout: bool,
        build_req: F,
    ) -> CoreResult<Response>
    where
        F: Fn(&Client) -> RequestBuilder,
    {
        match self
            .send_inner_optional(cancel, apply_total_timeout, false, build_req)
            .await?
        {
            Some(resp) => Ok(resp),
            None => Err(CoreError::new(
                ErrorCode::InternalError,
                "Unexpected empty response when 404 suppression is disabled",
            )),
        }
    }

    async fn send_inner_optional<F>(
        &self,
        cancel: &CancellationToken,
        apply_total_timeout: bool,
        none_on_not_found: bool,
        build_req: F,
    ) -> CoreResult<Option<Response>>
    where
        F: Fn(&Client) -> RequestBuilder,
    {
        if cancel.is_cancelled() {
            return Err(CoreError::new(
                ErrorCode::Cancelled,
                "Network request cancelled before dispatch",
            ));
        }

        let (client, config) = self.snapshot()?;
        let has_custom_proxy = matches!(config.proxy, ProxyConfig::Custom { .. });
        let req_timeout = Duration::from_millis(config.request_timeout_ms);
        let max_attempts = config.max_retries.saturating_add(1);

        let mut attempt: u32 = 0;
        loop {
            attempt += 1;

            let mut request = build_req(&client);
            if apply_total_timeout {
                request = request.timeout(req_timeout);
            }

            let send_fut = async {
                if apply_total_timeout {
                    send_once_with_cancel(request, cancel, has_custom_proxy).await
                } else {
                    match tokio::time::timeout(
                        req_timeout,
                        send_once_with_cancel(request, cancel, has_custom_proxy),
                    )
                    .await
                    {
                        Ok(res) => res,
                        Err(_) => Err(CoreError::retryable(
                            if has_custom_proxy {
                                ErrorCode::ProxyError
                            } else {
                                ErrorCode::NetworkError
                            },
                            "Timed out waiting for upstream response headers",
                        )),
                    }
                }
            };

            let outcome = match send_fut.await {
                Ok(resp) => {
                    if none_on_not_found && resp.status() == StatusCode::NOT_FOUND {
                        return Ok(None);
                    }
                    let retry_after = parse_retry_after(&resp);
                    match check_status(resp) {
                        Ok(ok_resp) => return Ok(Some(ok_resp)),
                        Err(err) => (err, retry_after),
                    }
                }
                Err(err) => (err, None),
            };

            let (err, retry_after) = outcome;
            if !err.retryable || attempt >= max_attempts {
                return Err(err);
            }

            let delay = retry_after.unwrap_or_else(|| compute_backoff(attempt));
            sleep_with_cancel(delay, cancel).await?;
        }
    }
}

async fn send_once_with_cancel(
    request: RequestBuilder,
    cancel: &CancellationToken,
    has_custom_proxy: bool,
) -> CoreResult<Response> {
    tokio::select! {
        biased;
        _ = cancel.cancelled() => {
            Err(CoreError::new(ErrorCode::Cancelled, "Network request cancelled"))
        }
        result = request.send() => {
            result.map_err(|err| map_reqwest_error(err, has_custom_proxy))
        }
    }
}

async fn read_text_with_cancel(
    response: Response,
    cancel: &CancellationToken,
) -> CoreResult<String> {
    tokio::select! {
        biased;
        _ = cancel.cancelled() => {
            Err(CoreError::new(ErrorCode::Cancelled, "Response read cancelled"))
        }
        result = response.text() => {
            result.map_err(|err| {
                CoreError::retryable(
                    ErrorCode::NetworkError,
                    "Failed to read upstream response body",
                )
                .with_detail(err.to_string())
            })
        }
    }
}

async fn sleep_with_cancel(duration: Duration, cancel: &CancellationToken) -> CoreResult<()> {
    tokio::select! {
        biased;
        _ = cancel.cancelled() => {
            Err(CoreError::new(ErrorCode::Cancelled, "Retry backoff cancelled"))
        }
        _ = tokio::time::sleep(duration) => Ok(())
    }
}

fn compute_backoff(attempt: u32) -> Duration {
    let shift = attempt.saturating_sub(1).min(6);
    let factor = 1u64.checked_shl(shift).unwrap_or(64);
    let ms = BASE_RETRY_DELAY_MS
        .saturating_mul(factor)
        .min(MAX_RETRY_DELAY_MS);
    Duration::from_millis(ms)
}

fn parse_retry_after(resp: &Response) -> Option<Duration> {
    let raw = resp.headers().get(reqwest::header::RETRY_AFTER)?;
    let secs = raw.to_str().ok()?.trim().parse::<u64>().ok()?;
    let clamped_ms = secs.saturating_mul(1_000).min(MAX_RETRY_DELAY_MS);
    Some(Duration::from_millis(clamped_ms))
}

fn check_status(resp: Response) -> CoreResult<Response> {
    let status = resp.status();
    if status.is_success() {
        return Ok(resp);
    }

    let status_u16 = status.as_u16();
    let reason = status.canonical_reason().unwrap_or("Unknown HTTP status");

    match status_u16 {
        401 | 403 => Err(CoreError::new(
            ErrorCode::Unauthorized,
            format!("Upstream rejected credentials with HTTP {status_u16} {reason}"),
        )),
        407 => Err(CoreError::new(
            ErrorCode::ProxyError,
            "Proxy server requires valid authentication (HTTP 407)",
        )),
        429 => Err(CoreError::retryable(
            ErrorCode::RateLimited,
            "Upstream provider rate limit exceeded (HTTP 429)",
        )),
        500..=599 => Err(CoreError::retryable(
            ErrorCode::ProviderError,
            format!("Upstream provider returned server error HTTP {status_u16} {reason}"),
        )),
        _ => Err(CoreError::new(
            ErrorCode::ProviderError,
            format!("Upstream provider returned HTTP {status_u16} {reason}"),
        )),
    }
}

fn map_reqwest_error(err: reqwest::Error, has_custom_proxy: bool) -> CoreError {
    let is_timeout = err.is_timeout();
    let is_connect = err.is_connect();
    let detail = err.without_url().to_string();

    if is_timeout {
        return CoreError::retryable(
            if has_custom_proxy {
                ErrorCode::ProxyError
            } else {
                ErrorCode::NetworkError
            },
            "Outbound HTTP request timed out",
        )
        .with_detail(detail);
    }

    if is_connect {
        return CoreError::retryable(
            if has_custom_proxy {
                ErrorCode::ProxyError
            } else {
                ErrorCode::NetworkError
            },
            if has_custom_proxy {
                "Failed to connect through configured proxy server"
            } else {
                "Failed to establish network connection to upstream host"
            },
        )
        .with_detail(detail);
    }

    CoreError::retryable(ErrorCode::NetworkError, "Outbound HTTP transport failed")
        .with_detail(detail)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use lyrics_types::{NetConfig, ProxyConfig, ProxyScheme};
    use serde::Deserialize;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    #[derive(Debug, Deserialize, PartialEq, Eq)]
    struct EchoPayload {
        ok: bool,
        attempts: usize,
    }

    async fn spawn_mock_http_server<F>(handler: F) -> String
    where
        F: Fn(usize, String) -> String + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind local mock listener");
        let addr = listener.local_addr().expect("mock local_addr");
        let counter = Arc::new(AtomicUsize::new(0));
        let handler = Arc::new(handler);

        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let count = counter.fetch_add(1, Ordering::SeqCst) + 1;
                let h = handler.clone();
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    let resp = h(count, req);
                    let _ = socket.write_all(resp.as_bytes()).await;
                    let _ = socket.shutdown().await;
                });
            }
        });

        format!("http://{addr}")
    }

    #[test]
    fn validates_invalid_configs_and_preserves_previous_client_on_failed_reload() {
        let client = NetClient::new(NetConfig {
            proxy: ProxyConfig::Direct,
            ..NetConfig::default()
        })
        .expect("direct config should succeed");

        let invalid_proxy = NetConfig {
            proxy: ProxyConfig::Custom {
                scheme: ProxyScheme::Socks5,
                host: "".to_string(),
                port: 1080,
                username: None,
                password: None,
            },
            ..NetConfig::default()
        };

        let err = client
            .update_config(invalid_proxy)
            .expect_err("empty proxy host must fail");
        assert_eq!(err.code, ErrorCode::ProxyError);

        // Ensure original config remained intact.
        assert_eq!(
            client.config().expect("read config").proxy,
            ProxyConfig::Direct
        );

        let zero_port = NetConfig {
            proxy: ProxyConfig::Custom {
                scheme: ProxyScheme::Http,
                host: "127.0.0.1".to_string(),
                port: 0,
                username: None,
                password: None,
            },
            ..NetConfig::default()
        };
        assert_eq!(
            client
                .update_config(zero_port)
                .expect_err("port 0 must fail")
                .code,
            ErrorCode::ProxyError
        );
    }

    #[tokio::test]
    async fn retries_transient_503_and_decodes_json() {
        let base_url = spawn_mock_http_server(|attempt, _req| {
            if attempt < 2 {
                "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_string()
            } else {
                let body = format!(r#"{{"ok":true,"attempts":{attempt}}}"#);
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                )
            }
        })
        .await;

        let client = NetClient::new(NetConfig {
            proxy: ProxyConfig::Direct,
            max_retries: 2,
            ..NetConfig::default()
        })
        .expect("build NetClient");

        let cancel = CancellationToken::new();
        let data: EchoPayload = client
            .get_json(&format!("{base_url}/health"), &cancel)
            .await
            .expect("second attempt should succeed");

        assert_eq!(
            data,
            EchoPayload {
                ok: true,
                attempts: 2
            }
        );
    }

    #[tokio::test]
    async fn does_not_retry_unauthorized_401() {
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_clone = hits.clone();
        let base_url = spawn_mock_http_server(move |_attempt, _req| {
            hits_clone.fetch_add(1, Ordering::SeqCst);
            "HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                .to_string()
        })
        .await;

        let client = NetClient::new(NetConfig {
            proxy: ProxyConfig::Direct,
            max_retries: 3,
            ..NetConfig::default()
        })
        .expect("build NetClient");

        let cancel = CancellationToken::new();
        let err = client
            .get_text(&format!("{base_url}/secret"), &cancel)
            .await
            .expect_err("401 must error");

        assert_eq!(err.code, ErrorCode::Unauthorized);
        assert!(!err.retryable);
        assert_eq!(hits.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn cancels_immediately_when_token_is_triggered() {
        let client = NetClient::new(NetConfig {
            proxy: ProxyConfig::Direct,
            ..NetConfig::default()
        })
        .expect("build NetClient");

        let cancel = CancellationToken::new();
        cancel.cancel();

        let err = client
            .get_text("http://127.0.0.1:1/never-called", &cancel)
            .await
            .expect_err("pre-cancelled token must abort");
        assert_eq!(err.code, ErrorCode::Cancelled);
    }

    #[tokio::test]
    async fn hot_reloads_custom_http_proxy_and_routes_traffic() {
        // Minimal mock HTTP proxy that inspects proxy-form request URI and responds directly.
        let proxy_listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock proxy");
        let proxy_addr = proxy_listener.local_addr().expect("proxy addr");

        tokio::spawn(async move {
            if let Ok((mut socket, _)) = proxy_listener.accept().await {
                let mut buf = vec![0u8; 4096];
                let n = socket.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let body = if req.contains("http://example.invalid/ping") {
                    "via-custom-proxy"
                } else {
                    "unexpected-request"
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = socket.write_all(resp.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
        });

        let client = NetClient::new(NetConfig {
            proxy: ProxyConfig::Direct,
            max_retries: 0,
            ..NetConfig::default()
        })
        .expect("build direct client");

        client
            .update_config(NetConfig {
                proxy: ProxyConfig::Custom {
                    scheme: ProxyScheme::Http,
                    host: "127.0.0.1".to_string(),
                    port: proxy_addr.port(),
                    username: None,
                    password: None,
                },
                max_retries: 0,
                ..NetConfig::default()
            })
            .expect("hot-reload custom HTTP proxy");

        let cancel = CancellationToken::new();
        let body = client
            .get_text("http://example.invalid/ping", &cancel)
            .await
            .expect("request routed through custom HTTP proxy should succeed");
        assert_eq!(body, "via-custom-proxy");
    }

    #[tokio::test]
    async fn test_connectivity_falls_back_from_405_head_to_get() {
        let base_url = spawn_mock_http_server(|_attempt, req| {
            if req.starts_with("HEAD ") {
                "HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_string()
            } else {
                "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".to_string()
            }
        })
        .await;

        let client = NetClient::new(NetConfig {
            proxy: ProxyConfig::Direct,
            ..NetConfig::default()
        })
        .expect("build NetClient");

        let cancel = CancellationToken::new();
        let latency = client
            .test_connectivity(&base_url, &cancel)
            .await
            .expect("connectivity check should succeed via GET fallback");
        assert!(latency < 5_000);
    }
}
