//! IMPERATIVE SHELL: pluggable judges. A judge is the function an external
//! agent implements to review a session. It can be a literal/file transcript,
//! another process, or the operator on stdin.

use std::fs;
use std::io::{BufRead, Read, Write};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::ports::{Answerer, Judge};

/// A judge whose review text is already known (typed by an agent beforehand).
pub struct LiteralJudge {
    text: String,
}

impl LiteralJudge {
    pub fn new(text: String) -> Self {
        Self { text }
    }
}

impl Judge for LiteralJudge {
    fn review(&self, _prompt: &str) -> Result<String, String> {
        Ok(self.text.clone())
    }
}

/// Read the review from a file. The `judge` CLI subcommand uses this so an
/// external agent can supply its verdict deterministically.
pub struct FileJudge {
    path: String,
}

impl FileJudge {
    pub fn new(path: &str) -> Self {
        Self {
            path: path.to_string(),
        }
    }
}

impl Judge for FileJudge {
    fn review(&self, _prompt: &str) -> Result<String, String> {
        fs::read_to_string(&self.path).map_err(|e| format!("read {}: {}", self.path, e))
    }
}

/// Delegate to another agent process. The prompt goes to stdin and the review
/// comes from stdout, with a bounded wait so a stuck agent cannot hang us.
pub struct CommandJudge {
    command: String,
    timeout_secs: u64,
}

impl CommandJudge {
    pub fn new(command: &str, timeout_secs: u64) -> Self {
        Self {
            command: command.to_string(),
            timeout_secs,
        }
    }
}

impl Judge for CommandJudge {
    fn review(&self, prompt: &str) -> Result<String, String> {
        let mut parts = self.command.split_whitespace();
        let program = parts
            .next()
            .ok_or_else(|| "empty judge command".to_string())?;
        let mut child = Command::new(program)
            .args(parts)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot start judge '{}': {}", program, e))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(prompt.as_bytes())
                .map_err(|e| format!("judge stdin failed: {}", e))?;
        }
        let deadline = Instant::now() + Duration::from_secs(self.timeout_secs.max(1));
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        return Err(format!("judge '{}' timed out", program));
                    }
                    thread::sleep(Duration::from_millis(20));
                }
                Err(error) => return Err(format!("judge wait failed: {}", error)),
            }
        };
        if !status.success() {
            return Err(format!("judge '{}' exited with {}", program, status));
        }
        let mut output = String::new();
        child
            .stdout
            .take()
            .ok_or_else(|| "judge produced no stdout".to_string())?
            .read_to_string(&mut output)
            .map_err(|e| e.to_string())?;
        Ok(output)
    }
}

/// The operator agent (me) answers the review prompt on stdin. Manual mode.
pub struct StdinJudge;

impl Judge for StdinJudge {
    fn review(&self, prompt: &str) -> Result<String, String> {
        println!("=== AI JUDGE (self) ===\n{}", prompt);
        let stdin = std::io::stdin();
        let mut lock = stdin.lock();
        let mut raw = String::new();
        loop {
            let mut line = String::new();
            let count = lock.read_line(&mut line).map_err(|e| e.to_string())?;
            if count == 0 || line.trim().is_empty() {
                break;
            }
            raw.push_str(&line);
            raw.push('\n');
        }
        Ok(raw)
    }
}

/// Conversational bridge: another agent app speaks to the harness over
/// stdio. The harness emits a JSON review request; the agent replies with a
/// JSON line carrying its review text.
pub struct StdioAgentJudge;

impl Judge for StdioAgentJudge {
    fn review(&self, prompt: &str) -> Result<String, String> {
        let request = format!(
            "{{\"type\":\"review_request\",\"prompt\":\"{}\"}}\n",
            crate::json::escape(prompt)
        );
        print!("{}", request);
        std::io::stdout().flush().map_err(|e| e.to_string())?;
        loop {
            let mut line = String::new();
            let count = std::io::stdin()
                .lock()
                .read_line(&mut line)
                .map_err(|e| e.to_string())?;
            if count == 0 {
                return Err("agent closed the connection before reviewing".to_string());
            }
            if crate::json::string_field(&line, "type").as_deref() != Some("review") {
                continue; // an unused answer or an earlier turn
            }
            return crate::json::string_field(&line, "text")
                .ok_or_else(|| "review message has no 'text' field".to_string());
        }
    }
}

/// Conversational bridge for mid-task questions: the harness emits a
/// `question` JSON line and an external agent replies with an `answer` line.
pub struct StdioAgentAnswerer;

impl Answerer for StdioAgentAnswerer {
    fn answer(&self, question: &str, context: &str) -> Result<String, String> {
        let request = format!(
            "{{\"type\":\"question\",\"question\":\"{}\",\"context\":\"{}\"}}\n",
            crate::json::escape(question),
            crate::json::escape(context)
        );
        print!("{}", request);
        std::io::stdout().flush().map_err(|e| e.to_string())?;
        loop {
            let mut line = String::new();
            let count = std::io::stdin()
                .lock()
                .read_line(&mut line)
                .map_err(|e| e.to_string())?;
            if count == 0 {
                return Err("agent closed the connection before answering".to_string());
            }
            if crate::json::string_field(&line, "type").as_deref() != Some("answer") {
                continue; // an earlier review or an unused turn
            }
            return crate::json::string_field(&line, "text")
                .ok_or_else(|| "answer message has no 'text' field".to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_and_file_judges_return_review_text() {
        let literal = LiteralJudge::new("VERDICT|accept|looks good".into());
        assert_eq!(literal.review("prompt").unwrap(), "VERDICT|accept|looks good");

        let dir = std::env::temp_dir().join(format!("harness-judge-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("review.txt");
        fs::write(&path, "VERDICT|revise|needs work\n").unwrap();
        let file = FileJudge::new(path.to_str().unwrap());
        assert!(file.review("prompt").unwrap().contains("VERDICT|revise"));
        let _ = fs::remove_dir_all(&dir);
    }
}
