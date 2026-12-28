//! Incremental Server-Sent Events parsing.
//!
//! Network chunks may split a line, an event, or a UTF-8 sequence anywhere, so
//! the parser buffers raw bytes until a line ends and only then decodes it.

use std::io::Read;

use anyhow::{Context, Result};

/// One dispatched SSE event. `event` is the `event:` field (empty for streams
/// that use only `data:` lines); `data` joins multiple `data:` lines with `\n`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SseEvent {
    pub event: String,
    pub data: String,
}

/// Whether the reader should keep draining the stream after an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SseStep {
    Continue,
    Stop,
}

/// Line-buffered SSE parser.
#[derive(Debug, Default)]
pub struct SseParser {
    pending: Vec<u8>,
    event: Option<String>,
    data: Vec<String>,
}

impl SseParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds raw bytes; returns every event completed by this chunk.
    pub fn push(&mut self, chunk: &[u8]) -> Vec<SseEvent> {
        self.pending.extend_from_slice(chunk);
        let mut events = Vec::new();
        while let Some(position) = self.pending.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = self.pending.drain(..=position).collect();
            if let Some(event) = self.process_line(&line[..line.len() - 1]) {
                events.push(event);
            }
        }
        events
    }

    /// Processes a trailing unterminated line and flushes any pending event.
    pub fn finish(&mut self) -> Vec<SseEvent> {
        let mut events = Vec::new();
        if !self.pending.is_empty() {
            let line = std::mem::take(&mut self.pending);
            if let Some(event) = self.process_line(&line) {
                events.push(event);
            }
        }
        if let Some(event) = self.flush() {
            events.push(event);
        }
        events
    }

    fn process_line(&mut self, line: &[u8]) -> Option<SseEvent> {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let line = String::from_utf8_lossy(line);
        if line.is_empty() {
            return self.flush();
        }
        if line.starts_with(':') {
            return None;
        }
        if let Some(value) = line.strip_prefix("event:") {
            self.event = Some(value.trim().to_owned());
        } else if let Some(value) = line.strip_prefix("data:") {
            self.data.push(value.trim().to_owned());
        }
        None
    }

    fn flush(&mut self) -> Option<SseEvent> {
        let event = self.event.take().unwrap_or_default();
        let data = std::mem::take(&mut self.data);
        if event.is_empty() && data.is_empty() {
            return None;
        }
        Some(SseEvent {
            event,
            data: data.join("\n"),
        })
    }
}

/// Reads SSE events from `reader`, calling `on_event` as each event completes.
/// Returning [`SseStep::Stop`] from the callback stops reading immediately.
pub fn read_sse<R: Read>(
    reader: &mut R,
    on_event: &mut dyn FnMut(SseEvent) -> Result<SseStep>,
) -> Result<()> {
    let mut parser = SseParser::new();
    let mut buffer = [0u8; 8192];
    loop {
        let read = reader
            .read(&mut buffer)
            .context("reading the provider's stream")?;
        if read == 0 {
            break;
        }
        for event in parser.push(&buffer[..read]) {
            if on_event(event)? == SseStep::Stop {
                return Ok(());
            }
        }
    }
    for event in parser.finish() {
        if on_event(event)? == SseStep::Stop {
            return Ok(());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn parser_buffers_split_lines_crlf_comments_and_multiline_data() {
        let stream = concat!(
            ": keep-alive\r\n\r\n",
            "event: content_block_delta\r\n",
            "data: {\"type\":\"content_block_delta\",\"delta\":{\"text\":\"héllo\"}}\r\n\r\n",
            "data: first line\n",
            "data: second line\n\n",
            "data: [DONE]\n\n",
        );
        let mut parser = SseParser::new();
        let mut events = Vec::new();
        // One byte per push splits lines, events, and UTF-8 sequences.
        for byte in stream.as_bytes() {
            events.extend(parser.push(std::slice::from_ref(byte)));
        }
        events.extend(parser.finish());
        assert_eq!(events.len(), 3);
        assert_eq!(events[0].event, "content_block_delta");
        assert_eq!(
            events[0].data,
            "{\"type\":\"content_block_delta\",\"delta\":{\"text\":\"héllo\"}}"
        );
        assert_eq!(events[1].event, "");
        assert_eq!(events[1].data, "first line\nsecond line");
        assert_eq!(events[2].data, "[DONE]");
    }

    #[test]
    fn finish_flushes_a_trailing_line_and_pending_event() {
        let mut parser = SseParser::new();
        assert!(parser.push(b"data: {\"a\":1}").is_empty());
        assert_eq!(
            parser.finish(),
            vec![SseEvent {
                event: String::new(),
                data: "{\"a\":1}".to_owned(),
            }]
        );
        assert!(parser.finish().is_empty());
    }

    #[test]
    fn read_sse_stops_when_the_handler_says_stop() {
        let mut input = Cursor::new(b"data: one\n\ndata: two\n\ndata: three\n\n".to_vec());
        let mut seen = Vec::new();
        read_sse(&mut input, &mut |event| {
            seen.push(event.data);
            Ok(if seen.len() == 2 {
                SseStep::Stop
            } else {
                SseStep::Continue
            })
        })
        .expect("read sse");
        assert_eq!(seen, vec!["one".to_owned(), "two".to_owned()]);
    }
}
