//! Incremental Server-Sent Events (SSE) stream reader with cancellation support.

use futures_util::StreamExt;
use lyrics_types::{CoreError, CoreResult, ErrorCode};
use reqwest::Response;
use tokio_util::sync::CancellationToken;

/// Consumes an HTTP `text/event-stream` [`Response`] line-by-line, invoking `on_data`
/// for each `data: ...` payload (stopping cleanly on `[DONE]` or EOF).
pub(crate) async fn consume_sse_data<F>(
    response: Response,
    cancel: &CancellationToken,
    mut on_data: F,
) -> CoreResult<()>
where
    F: FnMut(&str) -> CoreResult<()>,
{
    let mut stream = response.bytes_stream();
    let mut buffer = Vec::<u8>::new();

    loop {
        let next_chunk = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                return Err(CoreError::new(ErrorCode::Cancelled, "LLM SSE stream cancelled"));
            }
            chunk = stream.next() => chunk,
        };

        let Some(chunk_res) = next_chunk else {
            break;
        };

        let bytes = chunk_res.map_err(|err| {
            CoreError::retryable(
                ErrorCode::NetworkError,
                "Interrupted while reading LLM SSE stream",
            )
            .with_detail(err.to_string())
        })?;
        buffer.extend_from_slice(&bytes);

        // Drain every complete newline-terminated line from the buffer.
        while let Some(newline_pos) = buffer.iter().position(|&b| b == b'\n') {
            let line_bytes: Vec<u8> = buffer.drain(..=newline_pos).collect();
            let line = String::from_utf8_lossy(&line_bytes);
            if process_sse_line(&line, &mut on_data)? {
                return Ok(());
            }
        }
    }

    // Flush any trailing partial line without a final newline.
    if !buffer.is_empty() {
        let tail = String::from_utf8_lossy(&buffer);
        let _ = process_sse_line(&tail, &mut on_data)?;
    }

    Ok(())
}

/// Processes a single SSE line. Returns `Ok(true)` if the stream sent `[DONE]`.
fn process_sse_line<F>(raw_line: &str, on_data: &mut F) -> CoreResult<bool>
where
    F: FnMut(&str) -> CoreResult<()>,
{
    let trimmed = raw_line.trim_end_matches(['\r', '\n']);
    let Some(rest) = trimmed.strip_prefix("data:") else {
        return Ok(false);
    };
    let payload = rest.trim();
    if payload.is_empty() {
        return Ok(false);
    }
    if payload == "[DONE]" {
        return Ok(true);
    }
    on_data(payload)?;
    Ok(false)
}
