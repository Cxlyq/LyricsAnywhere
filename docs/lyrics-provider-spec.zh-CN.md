# LyricsAnywhere 第三方自定义歌词源协议规范（HTTP Protocol v1）

> 语言：[English](lyrics-provider-spec.md) | **简体中文**
> **适用范围**：`core/lyrics-core`（`CustomHttpLyricProvider`）及桌面端 / 移动端 **歌词供应源** 设置
> **协议版本**：`v1`（已冻结，仅允许向后兼容增量演进）

LyricsAnywhere 默认内置开源歌词源 **LRCLIB**，同时允许你自由添加任意数量的**自定义 HTTP 第三方歌词源**，并按需调整它们的检索优先级。

如果某个第三方歌词接口返回的是非标准结构、私有字段或需要特殊签名/解密，你可以对照本文档的标准数据结构，在本地起一个极简适配脚本（Python / Node.js / Go / Cloudflare Worker 等）将上游响应转换为标准 JSON，再直接喂给 LyricsAnywhere！

---

## 1. 多级瀑布流与优先级规则

每次为曲目匹配歌词时，`LyricsService` 严格按以下顺序检索：

1. **L0a — 用户手动导入歌词（`userdata.db`）**：最高优先级（除非显式指定其他来源）。
2. **L0b — 本地可清理缓存（`cache.db`）**：直接秒出（点击「重新获取」时跳过）。
3. **L1 / L2 — 已启用的远端歌词源（按 `priority` 从小到大依次检索）**：
   - `priority` 数值越小优先级越高（例如 `0` → `1` → `2`）。
   - 内置 **LRCLIB** 与所有自定义源在同一套优先级列表中——你可以把自定义源排在 LRCLIB **前面**、**后面**，或直接关闭 LRCLIB。
   - 若某源返回 HTTP `404 Not Found`（或 `instrumental: true` / 歌词为空），引擎会自动静默回退到下一个已启用的歌词源。
   - 若某源返回 HTTP 异常（`401`/`429`/`5xx`）或非法 JSON，引擎会记录错误但仍继续尝试后续低优先级源，全部失败后才向上报错。

---

## 2. 鉴权与全局代理

- 所有请求统一通过 `NetClient` 发出，自动复用全局代理设置（直连 / 系统代理 / HTTP / HTTPS / SOCKS5）、超时、重试与快速切歌取消令牌。
- **可选 API 密钥**：
  - 密钥仅保存在操作系统安全凭据库（Windows 凭据管理器 / Linux Secret Service），**绝不明文写入 `core-settings.json`**。
  - 填写了 `apiKey` 且未自定义 `authHeaderName` 时，默认发送：
    ```http
    Authorization: Bearer <apiKey>
    ```
  - 指定了 `authHeaderName`（如 `X-API-Key`）时，发送：
    ```http
    X-API-Key: <apiKey>
    ```

---

## 3. HTTP 接口与数据结构标准

为自定义歌词源配置基础地址 `baseUrl`，例如 `http://127.0.0.1:8787` 或 `https://lyrics.example.com`（末尾 `/` 会自动去除）。

### 3.1 `GET {baseUrl}/v1/match`（必填接口）

切歌自动匹配歌词及点击「测试歌词源」时调用。

#### Query 参数

| 参数名 | 类型 | 必填 | 说明 |
| :--- | :--- | :---: | :--- |
| `title` | `string` | 是 | 清洗后的歌曲标题（已剥离 `- Remastered` 等流媒体噪声后缀）。 |
| `artist` | `string` | 否 | 主歌手名称。 |
| `album` | `string` | 否 | 专辑名（由系统媒体会话提供时附带）。 |
| `durationMs` | `integer` | 否 | 歌曲时长（毫秒），建议用于区分同名翻唱 / TV Size 版本。 |

#### 响应体（`200 OK`，`Content-Type: application/json`）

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

| 字段 | 类型 | 必填 | 说明 |
| :--- | :--- | :---: | :--- |
| `syncedLyrics` | `string \| null` | 条件必填 | 标准 LRC（`[mm:ss.xx]`）、多时间戳 LRC、逐字增强 LRC（`<mm:ss.xx>`）或双语同时间戳 LRC（第二行自动识别为内嵌译文 `embeddedTranslation`）。优先于 `plainLyrics`。 |
| `plainLyrics` | `string \| null` | 条件必填 | 无时间轴纯文本歌词兜底。当 `instrumental` 为 `false` 时，`syncedLyrics` 与 `plainLyrics` 至少需有一项非空。 |
| `instrumental` | `boolean` | 否 | 默认 `false`；为 `true` 时视为纯音乐无歌词，自动回退下一个源。 |
| `id` | `string \| number` | 否 | 供应方曲目 ID（可选）。 |
| `title` / `artist` / `album` | `string \| null` | 否 | 辅助元信息。 |
| `durationMs` | `integer \| null` | 否 | 歌曲时长（毫秒）。 |
| `languageHint` | `string \| null` | 否 | 可选 BCP-47 语言提示（如 `"ja"`、`"en"`、`"zh-CN"`），留空时自动检测。 |

- **未命中曲目**：返回 HTTP **`404 Not Found`**（推荐），或 `200 OK` 且 `syncedLyrics` 与 `plainLyrics` 均为空。

---

### 3.2 `GET {baseUrl}/v1/search`（可选 — 开启 `supportsSearch: true` 时需实现）

在「歌词与 AI 精讲」手动输入关键词搜词时调用。

#### Query 参数

| 参数名 | 类型 | 必填 | 说明 |
| :--- | :--- | :---: | :--- |
| `q` | `string` | 是 | 用户输入的搜索关键词。 |
| `artist` | `string` | 否 | 可选歌手过滤。 |

#### 响应体（`200 OK`，`Content-Type: application/json`）

支持直接返回 JSON 数组 `[ ... ]` 或包裹对象 `{ "candidates": [ ... ] }`：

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

| 字段 | 类型 | 必填 | 兼容别名 |
| :--- | :--- | :---: | :--- |
| `candidateId` | `string \| number` | 是 | `id` |
| `title` | `string` | 是 | `trackName` |
| `artist` | `string` | 是 | `artistName` |
| `album` | `string \| null` | 否 | `albumName` |
| `durationMs` | `integer \| null` | 否 | — |
| `isSynced` | `boolean` | 否 | 默认 `false`。 |

---

### 3.3 `GET {baseUrl}/v1/lyrics/{candidateId}`（开启 `supportsSearch: true` 时必填）

用户在候选列表中点选某条结果后，按 `candidateId` 拉取完整歌词。

- **路径参数**：URL 编码后的 `candidateId`。
- **响应体**：与 [`GET /v1/match`](#31-get-baseurlv1match必填接口) 完全一致（`200 OK` 或 `404 Not Found`）。

---

## 4. HTTP 状态码约定

| 状态码 | LyricsAnywhere 行为 |
| :--- | :--- |
| `200 OK` | 解析并校验 JSON；若格式不合法则返回 `PROVIDER_ERROR` 及具体解析错误详因。 |
| `404 Not Found` | 判定为未找到，无报错静默顺延至下一优先级歌词源。 |
| `401` / `403` | 映射为 `UNAUTHORIZED`（鉴权失败，不重试）。 |
| `429` | 映射为 `RATE_LIMITED`（自动退避重试）。 |
| `5xx` | 映射为可重试的 `PROVIDER_ERROR`。 |

---

## 5. 本地适配服务极简参考模板（Python 3 零第三方依赖）

将下方脚本保存为 `local_lyrics_adapter.py`，按需改写数据源（可对接任意第三方 API 或本地 `.lrc` 目录），运行 `python3 local_lyrics_adapter.py`，随后在软件 **代理与 AI 服务 → 歌词供应源** 添加 **`http://127.0.0.1:8787`** 并点击「测试」即可立即使用：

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
