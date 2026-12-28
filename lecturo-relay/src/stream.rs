//! Token usage extraction from JSON completions and Server-Sent Events.

use serde_json::Value;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TokenUsage {
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
}

impl TokenUsage {
    pub fn total(&self) -> i64 {
        self.prompt_tokens + self.completion_tokens
    }
}

fn usage_from_usage_value(usage: &Value) -> TokenUsage {
    TokenUsage {
        prompt_tokens: usage
            .get("prompt_tokens")
            .and_then(Value::as_i64)
            .unwrap_or(0),
        completion_tokens: usage
            .get("completion_tokens")
            .and_then(Value::as_i64)
            .unwrap_or(0),
    }
}

/// Read `usage.prompt_tokens` and `usage.completion_tokens` from a complete
/// JSON response body. Missing fields and malformed or non-JSON bodies count
/// as zero tokens.
pub fn usage_from_json_body(body: &[u8]) -> TokenUsage {
    let Ok(value) = serde_json::from_slice::<Value>(body) else {
        return TokenUsage::default();
    };
    value
        .get("usage")
        .filter(|usage| !usage.is_null())
        .map(usage_from_usage_value)
        .unwrap_or_default()
}

/// Incrementally scans SSE `data:` lines for a JSON `usage` object.
///
/// Network chunks may split an SSE line anywhere; complete lines are processed
/// as they arrive and the final partial line is handled by [`Self::finish`].
/// Usage is a per-response snapshot, so the last reported values win.
#[derive(Debug, Default)]
pub struct SseUsageScanner {
    pending: Vec<u8>,
    usage: TokenUsage,
}

impl SseUsageScanner {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        self.pending.extend_from_slice(bytes);
        while let Some(position) = self.pending.iter().position(|byte| *byte == b'\n') {
            let mut line: Vec<u8> = self.pending.drain(..=position).collect();
            line.pop();
            self.process_line(&line);
        }
    }

    /// Process any trailing line without a newline and return the usage seen.
    pub fn finish(mut self) -> TokenUsage {
        if !self.pending.is_empty() {
            let line = std::mem::take(&mut self.pending);
            self.process_line(&line);
        }
        self.usage
    }

    pub fn usage(&self) -> TokenUsage {
        self.usage
    }

    fn process_line(&mut self, line: &[u8]) {
        let Ok(line) = std::str::from_utf8(line) else {
            return;
        };
        let line = line.trim_end_matches('\r');
        let Some(data) = line.strip_prefix("data:") else {
            return;
        };
        let data = data.trim();
        if data.is_empty() || data == "[DONE]" {
            return;
        }
        let Ok(value) = serde_json::from_str::<Value>(data) else {
            return;
        };
        let Some(usage) = value.get("usage").filter(|usage| usage.is_object()) else {
            return;
        };
        let parsed = usage_from_usage_value(usage);
        if usage.get("prompt_tokens").and_then(Value::as_i64).is_some() {
            self.usage.prompt_tokens = parsed.prompt_tokens;
        }
        if usage
            .get("completion_tokens")
            .and_then(Value::as_i64)
            .is_some()
        {
            self.usage.completion_tokens = parsed.completion_tokens;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_from_json_body_reads_both_counters() {
        let body = br#"{"choices":[],"usage":{"prompt_tokens":20,"completion_tokens":15,"total_tokens":35}}"#;
        assert_eq!(
            usage_from_json_body(body),
            TokenUsage {
                prompt_tokens: 20,
                completion_tokens: 15
            }
        );
    }

    #[test]
    fn usage_from_json_body_defaults_missing_fields_to_zero() {
        assert_eq!(
            usage_from_json_body(br#"{"usage":{"prompt_tokens":7}}"#),
            TokenUsage {
                prompt_tokens: 7,
                completion_tokens: 0
            }
        );
        assert_eq!(
            usage_from_json_body(br#"{"choices":[]}"#),
            TokenUsage::default()
        );
        assert_eq!(usage_from_json_body(b"not json"), TokenUsage::default());
        assert_eq!(
            usage_from_json_body(br#"{"usage":null}"#),
            TokenUsage::default()
        );
    }

    #[test]
    fn scanner_handles_usage_split_across_network_chunks() {
        let chunks: &[&[u8]] = &[
            b"data: {\"choices\":[{\"delta\":{\"content\":\"Hello\"}}]}\n\ndata: {\"choices\":[]",
            b",\"usa",
            b"ge\":{\"prompt_tokens\":11,\"completion_tokens\":3}}\n\ndata: [DONE]\n\n",
        ];
        let mut scanner = SseUsageScanner::new();
        for chunk in chunks {
            scanner.feed(chunk);
        }
        assert_eq!(
            scanner.finish(),
            TokenUsage {
                prompt_tokens: 11,
                completion_tokens: 3
            }
        );
    }

    #[test]
    fn scanner_handles_crlf_no_space_after_colon_and_final_line_without_newline() {
        let mut scanner = SseUsageScanner::new();
        scanner.feed(b": keep-alive\r\n");
        scanner.feed(b"data:{\"usage\":{\"prompt_tokens\":5,\"completion_tokens\":6}}\r\n\r\n");
        scanner.feed(b"data: [DONE]");
        assert_eq!(
            scanner.finish(),
            TokenUsage {
                prompt_tokens: 5,
                completion_tokens: 6
            }
        );
    }

    #[test]
    fn scanner_takes_the_latest_complete_usage() {
        let mut scanner = SseUsageScanner::new();
        scanner.feed(
            b"data: {\"usage\":{\"prompt_tokens\":1,\"completion_tokens\":2}}\n\
              data: {\"not_usage\":true}\n\
              data: {\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":20}}\n\
              data: [DONE]\n",
        );
        assert_eq!(
            scanner.finish(),
            TokenUsage {
                prompt_tokens: 10,
                completion_tokens: 20
            }
        );
    }

    #[test]
    fn scanner_ignores_non_usage_events_and_bad_json() {
        let mut scanner = SseUsageScanner::new();
        scanner.feed(b"event: message\nid: 1\ndata: not json\n\ndata: [DONE]\n\n");
        assert_eq!(scanner.finish(), TokenUsage::default());
    }
}
