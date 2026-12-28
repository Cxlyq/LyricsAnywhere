//! Proxy validation and `reqwest::Client` construction helpers.

use std::time::Duration;

use lyrics_types::{CoreError, CoreResult, ErrorCode, NetConfig, ProxyConfig, ProxyScheme};
use reqwest::{Client, Proxy};
use url::Url;

/// Validates [`NetConfig`] and builds a configured [`reqwest::Client`].
///
/// The client sets `connect_timeout` globally while leaving per-request total
/// timeout enforcement to unary callers so long-running streaming downloads and
/// LLM SSE streams are not prematurely terminated.
pub(crate) fn build_http_client(config: &NetConfig) -> CoreResult<Client> {
    validate_net_config(config)?;

    let mut builder = Client::builder()
        .connect_timeout(Duration::from_millis(config.connect_timeout_ms))
        .user_agent(config.user_agent.trim());

    builder = apply_proxy(builder, &config.proxy)?;

    builder.build().map_err(|err| {
        CoreError::new(
            ErrorCode::NetworkError,
            "Failed to initialize outbound HTTP client",
        )
        .with_detail(err.to_string())
    })
}

/// Validates basic bounds and proxy parameters before creating a client.
pub(crate) fn validate_net_config(config: &NetConfig) -> CoreResult<()> {
    if config.connect_timeout_ms == 0 {
        return Err(CoreError::new(
            ErrorCode::InvalidConfig,
            "Network connect_timeout_ms must be greater than zero",
        ));
    }
    if config.request_timeout_ms == 0 {
        return Err(CoreError::new(
            ErrorCode::InvalidConfig,
            "Network request_timeout_ms must be greater than zero",
        ));
    }
    if config.user_agent.trim().is_empty() {
        return Err(CoreError::new(
            ErrorCode::InvalidConfig,
            "Network user_agent must not be empty",
        ));
    }

    if let ProxyConfig::Custom { host, port, .. } = &config.proxy {
        let trimmed_host = host.trim();
        if trimmed_host.is_empty() {
            return Err(CoreError::new(
                ErrorCode::ProxyError,
                "Custom proxy host must not be empty",
            ));
        }
        if *port == 0 {
            return Err(CoreError::new(
                ErrorCode::ProxyError,
                "Custom proxy port must be between 1 and 65535",
            ));
        }
        if trimmed_host.contains("://") || trimmed_host.contains('/') || trimmed_host.contains(' ')
        {
            return Err(CoreError::new(
                ErrorCode::ProxyError,
                "Custom proxy host must be a bare hostname or IP address without scheme or path",
            ));
        }
    }

    Ok(())
}

/// Formats a credential-free proxy URL suitable for `reqwest::Proxy::all` and safe diagnostics.
pub(crate) fn format_proxy_url(scheme: ProxyScheme, host: &str, port: u16) -> CoreResult<String> {
    let scheme_str = match scheme {
        ProxyScheme::Http => "http",
        ProxyScheme::Https => "https",
        // Use socks5h so DNS resolution also goes through the proxy without local DNS leaks.
        ProxyScheme::Socks5 => "socks5h",
    };

    let trimmed = host.trim();
    let host_part = if trimmed.contains(':') && !trimmed.starts_with('[') {
        format!("[{trimmed}]")
    } else {
        trimmed.to_string()
    };

    let candidate = format!("{scheme_str}://{host_part}:{port}");
    let parsed = Url::parse(&candidate).map_err(|err| {
        CoreError::new(ErrorCode::ProxyError, "Invalid custom proxy address")
            .with_detail(err.to_string())
    })?;

    Ok(parsed.to_string())
}

fn apply_proxy(
    builder: reqwest::ClientBuilder,
    proxy_config: &ProxyConfig,
) -> CoreResult<reqwest::ClientBuilder> {
    match proxy_config {
        ProxyConfig::Direct => Ok(builder.no_proxy()),
        ProxyConfig::System => Ok(builder),
        ProxyConfig::Custom {
            scheme,
            host,
            port,
            username,
            password,
        } => {
            let proxy_url = format_proxy_url(*scheme, host, *port)?;
            let mut proxy = Proxy::all(&proxy_url).map_err(|err| {
                CoreError::new(
                    ErrorCode::ProxyError,
                    "Failed to apply custom proxy configuration",
                )
                .with_detail(err.to_string())
            })?;

            if let Some(user) = username.as_deref().filter(|u| !u.is_empty()) {
                proxy = proxy.basic_auth(user, password.as_deref().unwrap_or(""));
            }

            Ok(builder.proxy(proxy))
        }
    }
}

/// Validates that a connectivity test target URL uses `http` or `https`.
pub(crate) fn validate_http_url(raw_url: &str) -> CoreResult<Url> {
    let parsed = Url::parse(raw_url).map_err(|err| {
        CoreError::new(ErrorCode::InvalidConfig, "Invalid target URL").with_detail(err.to_string())
    })?;

    match parsed.scheme() {
        "http" | "https" => Ok(parsed),
        other => Err(CoreError::new(
            ErrorCode::InvalidConfig,
            format!("Unsupported URL scheme '{other}'; expected http or https"),
        )),
    }
}
