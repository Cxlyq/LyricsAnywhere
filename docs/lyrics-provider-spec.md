# LyricsAnywhere Custom Third-Party Lyrics Provider Specification (HTTP Protocol v1)

> Language: **English** | [简体中文](lyrics-provider-spec.zh-CN.md)
> **Applies to**: `core/lyrics-core` (`CustomHttpLyricProvider`) & Desktop / Android **Lyrics Sources** settings
> **Protocol Version**: `v1` *(Frozen, forward-compatible additive evolution)*

LyricsAnywhere ships with **LRCLIB** built in, and also lets you register any number of **custom HTTP lyrics providers** and arrange their waterfall priority freely.

If a third-party lyrics API uses a non-standard payload format, authentication scheme, or encryption, you can run a tiny local adapter service (Python, Node.js, Go, Cloudflare Worker, etc.) that translates that upstream API into the clean HTTP JSON contract defined below and feed it directly into LyricsAnywhere.

---

## 1. Waterfall Resolution & Priority Rules

When fetching lyrics for a track, `LyricsService` evaluates sources strictly in this order:

1. **L0a — User-Imported Manual Lyrics (`userdata.db`)**: Always wins unless explicitly overridden.
2. **L0b — Local Disposable Cache (`cache.db`)**: Instant hit unless the user clicks **Refetch** (`forceRefresh = true`).
3. **L1 / L2 — Enabled Remote Providers (sorted by ascending `priority`)**:
   - Lower `priority` number = queried earlier (e.g. `0` → `1` → `2`).
   - Built-in **LRCLIB** participates in the exact same list — you can place a custom provider **ahead of** LRCLIB, **behind** LRCLIB, or disable LRCLIB completely.
   - If a provider returns HTTP `404 Not Found` (or `instrumental: true` / no lyric text), the engine silently falls through to the next enabled provider.
   - If a provider returns an HTTP error (`401`, `429`, `5xx`) or malformed JSON, the engine records the error and still tries remaining lower-priority providers before reporting failure.

---

## 2. Authentication & Proxy

- All outbound requests flow through `NetClient`, automatically honoring your configured global proxy (`Direct` / `System` / `HTTP` / `HTTPS` / `SOCKS5`), timeouts, retries, and rapid-skip cancellation tokens.
- **Optional API Key**:
  - Stored exclusively in the OS secure credential vault (Windows Credential Manager / Linux Secret Service) — never written in plaintext to `core-settings.json`.
  - When `apiKey` is configured and `authHeaderName` is blank, LyricsAnywhere sends:
    ```http
    Authorization: Bearer <apiKey>
    ```
  - When `authHeaderName` is specified (e.g. `X-API-Key`), LyricsAnywhere sends:
    ```http
    X-API-Key: <apiKey>
    ```

---

## 3. HTTP Endpoints & Data Schema

Configure a provider with a `baseUrl` such as `http://127.0.0.1:8787` or `https://lyrics.example.com` (trailing `/` is trimmed automatically).

### 3.1 `GET {baseUrl}/v1/match` *(Required)*

Automatic best-match lookup triggered when a track starts playing or when clicking **Test Provider**.

#### Query Parameters

| Parameter | Type | Required | Description |
| :--- | :--- | :---: | :--- |
| `title` | `string` | Yes | Cleaned track title (streaming suffixes like `- Remastered` stripped). |
| `artist` | `string` | No | Primary artist name. |
| `album` | `string` | No | Album name, when reported by the OS media session. |
| `durationMs` | `integer` | No | Track duration in milliseconds (strongly recommended for disambiguation). |

#### Response (`200 OK`, `Content-Type: application/json`)

```json
{
  "id": "track-26831414",
  "title": "夜に駆ける",
  "artist": "YOASOBI",
  "album": "THE BOOK",
  "durationMs": 261000,
  "instrumental": false,
  "syncedLyrics": "[00:12.00]沈むように溶けてゆくように\n[00:16.00]二人だけの空が広がる夜に",
  "plainLyrics": "沈むように溶けてゆくように\n二人だけの空が広がる夜に",
  "languageHint": "ja"
}
```

| Field | Type | Required | Notes |
| :--- | :--- | :---: | :--- |
| `syncedLyrics` | `string \| null` | Conditional | Standard LRC (`[mm:ss.xx]`), multi-timestamp LRC, enhanced word-level LRC (`<mm:ss.xx>`), or dual-language same-timestamp LRC (second line automatically becomes `embeddedTranslation`). Preferred over `plainLyrics`. |
| `plainLyrics` | `string \| null` | Conditional | Unsynced plain lyrics fallback. At least one of `syncedLyrics` or `plainLyrics` must be non-empty when `instrumental` is `false`. |
| `instrumental` | `boolean` | No | Defaults to `false`. When `true`, treated as "no lyrics" (falls through to next provider). |
| `id` | `string \| number` | No | Optional provider-side track identifier. |
| `title` / `artist` / `album` | `string \| null` | No | Informational metadata. |
| `durationMs` | `integer \| null` | No | Track duration in milliseconds. |
| `languageHint` | `string \| null` | No | Optional BCP-47 hint (e.g. `"ja"`, `"en"`, `"zh-CN"`). Auto-detected if omitted. |

- **No match**: Return HTTP **`404 Not Found`** (recommended) or `200 OK` with `"syncedLyrics": null, "plainLyrics": null`.

---

### 3.2 `GET {baseUrl}/v1/search` *(Optional — required when `supportsSearch: true`)*

Manual keyword search invoked from the **Lyrics & AI Explainer** search bar.

#### Query Parameters

| Parameter | Type | Required | Description |
| :--- | :--- | :---: | :--- |
| `q` | `string` | Yes | Free-text keyword entered by the user. |
| `artist` | `string` | No | Optional artist filter. |

#### Response (`200 OK`, `Content-Type: application/json`)

Either a top-level JSON array `[ ... ]` or a wrapped object `{ "candidates": [ ... ] }`:

```json
{
  "candidates": [
    {
      "candidateId": "track-26831414",
      "title": "夜に駆ける",
      "artist": "YOASOBI",
      "album": "THE BOOK",
      "durationMs": 261000,
      "isSynced": true
    }
  ]
}
```

| Field | Type | Required | Accepted Aliases |
| :--- | :--- | :---: | :--- |
| `candidateId` | `string \| number` | Yes | `id` |
| `title` | `string` | Yes | `trackName` |
| `artist` | `string` | Yes | `artistName` |
| `album` | `string \| null` | No | `albumName` |
| `durationMs` | `integer \| null` | No | — |
| `isSynced` | `boolean` | No | Defaults to `false`. |

---

### 3.3 `GET {baseUrl}/v1/lyrics/{candidateId}` *(Required when `supportsSearch: true`)*

Fetches the full lyrics document for a candidate selected from `/v1/search`.

- **Path parameter**: URL-encoded `candidateId` returned by `/v1/search`.
- **Response**: Exact same JSON object schema as [`GET /v1/match`](#31-get-baseurlv1match-required) (`200 OK` or `404 Not Found`).

---

## 4. HTTP Status Code Semantics

| Status | Meaning in LyricsAnywhere |
| :--- | :--- |
| `200 OK` | JSON payload parsed & validated. Invalid JSON or unexpected types fail with `PROVIDER_ERROR` and detailed parse reason. |
| `404 Not Found` | Track/candidate not found — cleanly continues to the next enabled provider in the waterfall. |
| `401` / `403` | Mapped to `UNAUTHORIZED` (check API key / header name). Not retried. |
| `429` | Mapped to `RATE_LIMITED` (retried with backoff / `Retry-After`). |
| `5xx` | Mapped to retryable `PROVIDER_ERROR`. |

---

## 5. Minimal Local Adapter Reference (Python 3, Zero Dependencies)

Save as `local_lyrics_adapter.py`, customize `lookup_upstream(...)` for any API or local folder of `.lrc` files, run `python3 local_lyrics_adapter.py`, and add **`http://127.0.0.1:8787`** in **Proxy & AI Services → Lyrics Sources**:

```python
#!/usr/bin/env python3
"""Minimal LyricsAnywhere Custom Lyrics Provider v1 local adapter (stdlib only)."""
import json
from http.server import BaseHTTPRequestHandler, HTTPServer
from urllib.parse import parse_qs, unquote, urlparse

SAMPLE_DB = {
    "demo-1": {
        "id": "demo-1",
        "title": "夜に駆ける",
        "artist": "YOASOBI",
        "album": "THE BOOK",
        "durationMs": 261000,
        "syncedLyrics": "[00:12.00]沈むように溶けてゆくように\n[00:16.00]二人だけの空が広がる夜に",
        "languageHint": "ja",
    }
}

class AdapterHandler(BaseHTTPRequestHandler):
    def _send_json(self, status: int, payload) -> None:
        raw = json.dumps(payload, ensure_ascii=False).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def do_GET(self) -> None:
        parsed = urlparse(self.path)
        qs = parse_qs(parsed.query)

        if parsed.path == "/v1/match":
            title = (qs.get("title") or [""])[0].strip().lower()
            for item in SAMPLE_DB.values():
                if title and title in item["title"].lower():
                    return self._send_json(200, item)
            return self._send_json(404, {"error": "not found"})

        if parsed.path == "/v1/search":
            q = (qs.get("q") or [""])[0].strip().lower()
            hits = [
                {
                    "candidateId": item["id"],
                    "title": item["title"],
                    "artist": item["artist"],
                    "album": item.get("album"),
                    "durationMs": item.get("durationMs"),
                    "isSynced": bool(item.get("syncedLyrics")),
                }
                for item in SAMPLE_DB.values()
                if not q or q in item["title"].lower() or q in item["artist"].lower()
            ]
            return self._send_json(200, {"candidates": hits})

        if parsed.path.startswith("/v1/lyrics/"):
            cid = unquote(parsed.path.removeprefix("/v1/lyrics/"))
            if cid in SAMPLE_DB:
                return self._send_json(200, SAMPLE_DB[cid])
            return self._send_json(404, {"error": "not found"})

        self._send_json(404, {"error": "unknown endpoint"})

if __name__ == "__main__":
    print("Listening on http://127.0.0.1:8787 ...")
    HTTPServer(("127.0.0.1", 8787), AdapterHandler).serve_forever()
```
