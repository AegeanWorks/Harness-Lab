//! PURE minimal JSON string helpers for model responses. No dependencies,
//! no I/O — the HTTP shell feeds this plain text.

/// JSON string escaping.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(ch) = it.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('u') => {
                let hex: String = (0..4).filter_map(|_| it.next()).collect();
                if let Ok(code) = u32::from_str_radix(&hex, 16) {
                    if let Some(c) = char::from_u32(code) {
                        out.push(c);
                    }
                }
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// Find the byte offset just after `"key"` in a JSON object.
fn key_end(text: &str, key: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let needle = key.as_bytes();
    let mut i = 0usize;
    while i + needle.len() + 2 <= bytes.len() {
        if bytes[i] == b'"'
            && &bytes[i + 1..i + 1 + needle.len()] == needle
            && bytes[i + 1 + needle.len()] == b'"'
        {
            return Some(i + needle.len() + 2);
        }
        i += 1;
    }
    None
}

/// Read a top-level string field. Enough for `{"response": "..."}` and for
/// the message content of a single-choice chat completion.
pub fn string_field(text: &str, key: &str) -> Option<String> {
    let after_key = key_end(text, key)?;
    let rest = &text[after_key..];
    let colon = rest.find(':')?;
    let value = rest[colon + 1..].trim_start();
    let body = value.strip_prefix('"')?;
    let mut escaped = false;
    let mut end = None;
    for (index, ch) in body.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '"' => {
                end = Some(index);
                break;
            }
            _ => {}
        }
    }
    Some(unescape(&body[..end?]))
}

/// Read every occurrence of a string field (e.g. each tool call's `name`).
pub fn string_fields(text: &str, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    loop {
        let Some(index) = rest.find('"') else { break };
        let after_quote = &rest[index + 1..];
        if !after_quote.starts_with(key) {
            rest = after_quote;
            continue;
        }
        let after_key = &after_quote[key.len()..];
        if !after_key.starts_with('"') {
            rest = after_key;
            continue;
        }
        let Some(after_colon) = after_key[1..].trim_start().strip_prefix(':') else {
            rest = after_key;
            continue;
        };
        let Some(value_start) = after_colon.trim_start().strip_prefix('"') else {
            rest = after_key;
            continue;
        };
        let mut escaped = false;
        let mut end = None;
        for (position, ch) in value_start.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            match ch {
                '\\' => escaped = true,
                '"' => {
                    end = Some(position);
                    break;
                }
                _ => {}
            }
        }
        match end {
            Some(position) => {
                out.push(unescape(&value_start[..position]));
                rest = &value_start[position + 1..];
            }
            None => break,
        }
    }
    out
}

/// Read an integer field from a JSON object (llama.cpp `usage` numbers).
pub fn number_field(text: &str, key: &str) -> Option<u64> {
    let pos = key_end(text, key)?;
    let rest = &text[pos..];
    let colon = rest.find(':')?;
    let value = rest[colon + 1..].trim_start();
    let end = value
        .find(|ch: char| !ch.is_ascii_digit())
        .unwrap_or(value.len());
    value[..end].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_ollama_response_field() {
        let body = r#"{"model":"local","response":"NEED|add|fn()|1|sum\nfinal answer","done":true}"#;
        let text = string_field(body, "response").unwrap();
        assert!(text.starts_with("NEED|add|"));
        assert!(text.contains('\n'));
    }

    #[test]
    fn reads_openai_message_content() {
        let body = r#"{"choices":[{"message":{"role":"assistant","content":"answer: 5"}}]}"#;
        assert_eq!(string_field(body, "content").unwrap(), "answer: 5");
    }

    #[test]
    fn reads_repeated_tool_names() {
        let body = r#"{"tool_calls":[{"function":{"name":"add","arguments":"{}"}},{"function":{"name":"format","arguments":"{}"}}]}"#;
        assert_eq!(string_fields(body, "name"), vec!["add", "format"]);
    }

    #[test]
    fn reads_usage_numbers() {
        let body = r#"{"usage":{"prompt_tokens":1525,"completion_tokens":7,"total_tokens":1532}}"#;
        assert_eq!(number_field(body, "prompt_tokens"), Some(1525));
        assert_eq!(number_field(body, "completion_tokens"), Some(7));
        assert_eq!(number_field(body, "total_tokens"), Some(1532));
        assert_eq!(number_field(body, "missing"), None);
    }

    #[test]
    fn escapes_and_handles_missing_fields() {
        assert_eq!(escape("a\"b\n"), "a\\\"b\\n");
        assert!(string_field("{}", "response").is_none());
        assert!(string_field(r#"{"response":42}"#, "response").is_none());
    }
}
