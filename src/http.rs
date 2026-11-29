//! IMPERATIVE SHELL: real HTTP model adapter. Standard library only.
//!
//! Docking a local model means constructing one of these with the model name
//! and endpoint; the harness core never learns that HTTP exists.

use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::str::FromStr;
use std::time::{Duration, Instant};

use crate::json::{escape, number_field, string_field, string_fields};
use crate::model::{ModelAdapter, ModelResponse, TaskBrief};
use crate::prompt::build_prompt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Api {
    Ollama,
    Openai,
}

impl FromStr for Api {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "ollama" => Ok(Api::Ollama),
            "openai" | "openai-compatible" => Ok(Api::Openai),
            other => Err(format!("unknown --api '{}'; expected ollama|openai", other)),
        }
    }
}

/// Adapter for a local model served over plain HTTP.
pub struct HttpAdapter {
    model: String,
    host: String,
    port: u16,
    path: String,
    api: Api,
    timeout_secs: u64,
}

/// A local model may be slow under CPU load; a timed-out turn is safe to
/// retry once because generation is idempotent for our protocol.
fn is_retryable(kind: io::ErrorKind) -> bool {
    matches!(
        kind,
        io::ErrorKind::TimedOut
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::BrokenPipe
            | io::ErrorKind::UnexpectedEof
    )
}

impl HttpAdapter {
    pub fn new(model: &str, endpoint: &str, api: Api, timeout_secs: u64) -> Result<Self, String> {
        let rest = endpoint.strip_prefix("http://").ok_or_else(|| {
            "endpoint must start with http:// (this std-only adapter does not do TLS)".to_string()
        })?;
        let (authority, path) = match rest.find('/') {
            Some(index) => (&rest[..index], &rest[index..]),
            None => (rest, ""),
        };
        let (host, port) = match authority.rfind(':') {
            Some(index) => (
                authority[..index].to_string(),
                authority[index + 1..]
                    .parse::<u16>()
                    .map_err(|e| format!("bad port in '{}': {}", endpoint, e))?,
            ),
            None => (authority.to_string(), 80),
        };
        if host.is_empty() || timeout_secs == 0 {
            return Err("endpoint needs a host and a positive timeout".to_string());
        }
        let default_path = match api {
            Api::Ollama => "/api/generate",
            Api::Openai => "/v1/chat/completions",
        };
        Ok(Self {
            model: model.to_string(),
            host,
            port,
            path: if path.is_empty() {
                default_path.to_string()
            } else {
                path.to_string()
            },
            api,
            timeout_secs,
        })
    }

    fn request_body(&self, prompt: &str) -> String {
        match self.api {
            Api::Ollama => format!(
                "{{\"model\":\"{}\",\"prompt\":\"{}\",\"stream\":false}}",
                escape(&self.model),
                escape(prompt)
            ),
            Api::Openai => format!(
                "{{\"model\":\"{}\",\"messages\":[{{\"role\":\"user\",\"content\":\"{}\"}}],\"stream\":false}}",
                escape(&self.model),
                escape(prompt)
            ),
        }
    }

    fn extract(&self, body: &str) -> Result<String, String> {
        match self.api {
            Api::Ollama => string_field(body, "response")
                .ok_or_else(|| "Ollama response has no 'response' string".to_string()),
            Api::Openai => {
                let from = body.find("\"choices\"").map(|index| &body[index..]).unwrap_or(body);
                string_field(from, "content")
                    .ok_or_else(|| "OpenAI response has no choices[0].message.content".to_string())
            }
        }
    }
}

/// Minimal chunked-transfer decoder for local servers that do not set
/// Content-Length. Pure string transform, kept beside the shell that uses it.
fn dechunk(raw: &str) -> String {
    let mut out = String::new();
    let mut rest = raw;
    while let Some((line, tail)) = rest.split_once("\r\n") {
        let Ok(size) = usize::from_str_radix(line.trim(), 16) else {
            break;
        };
        if size == 0 || tail.len() < size {
            break;
        }
        out.push_str(&tail[..size]);
        rest = tail[size..].strip_prefix("\r\n").unwrap_or(&tail[size..]);
    }
    out
}

impl HttpAdapter {
    fn send_once(&self, body: &str) -> io::Result<String> {
        let address = (self.host.as_str(), self.port)
            .to_socket_addrs()?
            .next()
            .ok_or_else(|| io::Error::new(io::ErrorKind::Other, "no address for model host"))?;
        let timeout = Duration::from_secs(self.timeout_secs);
        let mut stream = TcpStream::connect_timeout(&address, timeout)?;
        stream.set_read_timeout(Some(timeout))?;
        stream.set_write_timeout(Some(timeout))?;

        let request = format!(
            "POST {} HTTP/1.1\r\nHost: {}:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            self.path,
            self.host,
            self.port,
            body.len(),
            body
        );
        stream.write_all(request.as_bytes())?;
        let mut raw = String::new();
        stream.read_to_string(&mut raw)?;
        Ok(raw)
    }
}

impl ModelAdapter for HttpAdapter {
    fn name(&self) -> &str {
        &self.model
    }

    fn respond(&self, brief: &TaskBrief) -> Result<ModelResponse, String> {
        let body = self.request_body(&build_prompt(brief));
        // A local server may drop a just-accepted connection. Retry a reset
        // once before failing; generation is idempotent for our purposes.
        let mut raw = String::new();
        let mut call_ms = 0u128;
        for attempt in 0..2 {
            let started = Instant::now();
            match self.send_once(&body) {
                Ok(response) => {
                    call_ms = started.elapsed().as_millis();
                    raw = response;
                    break;
                }
                Err(error) => {
                    if attempt == 1 || !is_retryable(error.kind()) {
                        return Err(format!(
                            "model at {}:{} failed: {}",
                            self.host, self.port, error
                        ));
                    }
                }
            }
        }
        let (headers, payload) = raw
            .split_once("\r\n\r\n")
            .ok_or_else(|| "malformed HTTP response from model".to_string())?;
        let status = headers.lines().next().unwrap_or("");
        if !status.contains(" 200 ") {
            return Err(format!(
                "model returned '{}': {}",
                status,
                payload.chars().take(200).collect::<String>()
            ));
        }
        let payload = if headers.to_ascii_lowercase().contains("chunked") {
            dechunk(payload)
        } else {
            payload.to_string()
        };
        Ok(ModelResponse {
            raw: self.extract(&payload)?,
            prompt_tokens: number_field(&payload, "prompt_tokens"),
            completion_tokens: number_field(&payload, "completion_tokens"),
            total_tokens: number_field(&payload, "total_tokens"),
            call_ms,
            tool_calls: if payload.contains("tool_calls") || payload.contains("function_call") {
                string_fields(&payload, "name")
            } else {
                Vec::new()
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[test]
    fn timeouts_are_retryable_for_a_local_model() {
        assert!(is_retryable(io::ErrorKind::TimedOut));
        assert!(is_retryable(io::ErrorKind::ConnectionReset));
        assert!(!is_retryable(io::ErrorKind::InvalidData));
    }

    fn parses_endpoint_and_defaults_the_path() {
        let ollama = HttpAdapter::new("m", "http://127.0.0.1:11434", Api::Ollama, 5).unwrap();
        assert_eq!(ollama.host, "127.0.0.1");
        assert_eq!(ollama.port, 11434);
        assert_eq!(ollama.path, "/api/generate");

        let openai = HttpAdapter::new("m", "http://localhost:8080/v1/chat/completions", Api::Openai, 5).unwrap();
        assert_eq!(openai.path, "/v1/chat/completions");
        assert!(HttpAdapter::new("m", "https://localhost", Api::Ollama, 5).is_err());
        assert!(HttpAdapter::new("m", "http://localhost:99999", Api::Ollama, 5).is_err());
    }

    #[test]
    fn builds_both_wire_formats() {
        let ollama = HttpAdapter::new("local-a", "http://x:1", Api::Ollama, 5).unwrap();
        let body = ollama.request_body("say \"hi\"");
        assert!(body.contains("\"model\":\"local-a\""));
        assert!(body.contains("say \\\"hi\\\""));
        assert!(body.contains("\"stream\":false"));

        let openai = HttpAdapter::new("local-b", "http://x:1", Api::Openai, 5).unwrap();
        let body = openai.request_body("hello");
        assert!(body.contains("\"messages\":[{\"role\":\"user\""));
    }

    #[test]
    fn extracts_model_text_and_rejects_missing_fields() {
        let ollama = HttpAdapter::new("m", "http://x:1", Api::Ollama, 5).unwrap();
        assert_eq!(ollama.extract("{\"response\":\"NEED|x|||\"}").unwrap(), "NEED|x|||");
        assert!(ollama.extract("{}").is_err());
        let openai = HttpAdapter::new("m", "http://x:1", Api::Openai, 5).unwrap();
        assert_eq!(
            openai
                .extract("{\"choices\":[{\"message\":{\"content\":\"answer\"}}]}")
                .unwrap(),
            "answer"
        );
    }

    #[test]
    fn decodes_chunked_payloads() {
        let raw = "5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n";
        assert_eq!(dechunk(raw), "hello world");
    }
}
