//! Deterministic tool calls for small workers.
//!
//! A 135M model cannot reliably compute a clamp or a word count, but it can
//! often *route*: copy the operation name and the literal from the task. This
//! module holds the compiled-in operations and the one-line protocol
//!
//! ```text
//! CALL|<name>|<argument copied from the task>
//! ```
//!
//! Every result still passes the normal verifier gate, so a wrong call can
//! never silently complete a task.

/// One operation: its name, the argument shape, and a worked example.
pub struct Tool {
    pub name: &'static str,
    pub arg_hint: &'static str,
    pub example: &'static str,
}

pub const TOOLS: &[Tool] = &[
    Tool { name: "add", arg_hint: "two integers, e.g. 2 and 3", example: "CALL|add|2 and 3" },
    Tool { name: "max_of_two", arg_hint: "two integers, e.g. 7 and 4", example: "CALL|max_of_two|7 and 4" },
    Tool { name: "format_result", arg_hint: "label and integer, e.g. sum, 5", example: "CALL|format_result|sum, 5" },
    Tool { name: "filter_evens", arg_hint: "a list of integers, e.g. 1, 2, 3, 4, 5, 6", example: "CALL|filter_evens|1, 2, 3, 4, 5, 6" },
    Tool { name: "uppercase", arg_hint: "one word, e.g. harness", example: "CALL|uppercase|harness" },
    Tool { name: "third_char", arg_hint: "one word, e.g. harness", example: "CALL|third_char|harness" },
    Tool { name: "word_count", arg_hint: "a sentence, e.g. the quick brown fox", example: "CALL|word_count|the quick brown fox" },
    Tool { name: "is_palindrome", arg_hint: "one word, e.g. level", example: "CALL|is_palindrome|level" },
    Tool { name: "double_list", arg_hint: "a list of integers, e.g. 1, 2, 3", example: "CALL|double_list|1, 2, 3" },
    Tool { name: "clamp_value", arg_hint: "value, low and high, e.g. 12, 0, 10", example: "CALL|clamp_value|12, 0, 10" },
    Tool { name: "reverse_text", arg_hint: "one word, e.g. harness", example: "CALL|reverse_text|harness" },
];

/// The prompt block that teaches the protocol, one exact line per tool.
pub fn catalogue() -> String {
    let mut out = String::from(
        "Call exactly one operation by writing one line:\nCALL|<name>|<argument copied from the task>\nOperations:\n",
    );
    for tool in TOOLS {
        out.push_str(&format!("  {}   ({})\n", tool.example, tool.arg_hint));
    }
    out
}

/// Parse the first `CALL|name|argument` line of a reply.
pub fn parse_call(raw: &str) -> Option<(String, String)> {
    for line in raw.lines() {
        let line = line.trim().trim_start_matches(['`', '"', '\'']).trim();
        let Some(rest) = line.strip_prefix("CALL|") else {
            continue;
        };
        let mut parts = rest.splitn(2, '|');
        let name = parts.next()?.trim();
        let arg = parts.next()?.trim().trim_end_matches(['`', '"', '\'']).trim();
        if name.is_empty() || arg.is_empty() {
            continue;
        }
        return Some((name.to_string(), arg.to_string()));
    }
    None
}

/// Execute one operation. Unknown names and unusable arguments return None.
pub fn call(name: &str, arg: &str) -> Option<String> {
    let name = name.trim().to_ascii_lowercase();
    match name.as_str() {
        "add" => {
            let values = integers(arg);
            if values.len() < 2 {
                return None;
            }
            Some((values[0] + values[1]).to_string())
        }
        "max_of_two" => {
            let values = integers(arg);
            if values.len() < 2 {
                return None;
            }
            Some(values[0].max(values[1]).to_string())
        }
        "format_result" => {
            let (label, rest) = arg.split_once(',')?;
            let value = integers(rest).first().copied()?;
            let label = label.trim().trim_matches(['"', '\'']);
            if label.is_empty() {
                return None;
            }
            Some(format!("{}={}", label, value))
        }
        "filter_evens" => {
            let values = integers(arg);
            if values.is_empty() {
                return None;
            }
            let kept: Vec<i64> = values.into_iter().filter(|n| n % 2 == 0).collect();
            Some(format_list(&kept))
        }
        "double_list" => {
            let values = integers(arg);
            if values.is_empty() {
                return None;
            }
            let doubled: Vec<i64> = values.into_iter().map(|n| n * 2).collect();
            Some(format_list(&doubled))
        }
        "clamp_value" => {
            let values = integers(arg);
            if values.len() < 3 {
                return None;
            }
            let (value, low, high) = (values[0], values[1].min(values[2]), values[1].max(values[2]));
            Some(value.clamp(low, high).to_string())
        }
        "uppercase" => {
            let word = word(arg)?;
            Some(word.to_uppercase())
        }
        "reverse_text" => {
            let word = word(arg)?;
            Some(word.chars().rev().collect())
        }
        "third_char" => {
            let word = word(arg)?;
            Some(word.chars().nth(2)?.to_string())
        }
        "word_count" => {
            let words = arg.split_whitespace().filter(|w| !w.is_empty()).count();
            if words == 0 {
                return None;
            }
            Some(words.to_string())
        }
        "is_palindrome" => {
            let word = word(arg)?;
            let reversed: String = word.chars().rev().collect();
            Some(if word == reversed { "true" } else { "false" }.to_string())
        }
        _ => None,
    }
}

/// First word of the argument, with quotes and surrounding punctuation gone.
fn word(arg: &str) -> Option<String> {
    let cleaned = arg
        .trim()
        .trim_matches(['"', '\'', '`'])
        .trim_end_matches('.')
        .trim();
    let word = cleaned.split_whitespace().find(|part| !part.is_empty())?;
    Some(word.to_string())
}

/// Every integer in the argument, in order. A minus sign binds to the digits.
fn integers(arg: &str) -> Vec<i64> {
    let mut values = Vec::new();
    let mut digits = String::new();
    let mut negative = false;
    for ch in arg.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else if ch == '-' && digits.is_empty() {
            negative = true;
        } else if !digits.is_empty() {
            if let Ok(mut value) = digits.parse::<i64>() {
                if negative {
                    value = -value;
                }
                values.push(value);
            }
            digits.clear();
            negative = false;
        }
    }
    if !digits.is_empty() {
        if let Ok(mut value) = digits.parse::<i64>() {
            if negative {
                value = -value;
            }
            values.push(value);
        }
    }
    values
}

fn format_list(values: &[i64]) -> String {
    let inner = values
        .iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    format!("[{}]", inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_documented_tool_executes_its_example() {
        for tool in TOOLS {
            let Some((name, arg)) = parse_call(tool.example) else {
                panic!("example did not parse: {}", tool.example);
            };
            assert_eq!(name, tool.name, "{}", tool.example);
            assert!(call(&name, &arg).is_some(), "{} returned None", tool.example);
        }
    }

    #[test]
    fn tools_cover_the_task_samples() {
        let cases = [
            ("add", "2 and 3", "5"),
            ("max_of_two", "7 and 4", "7"),
            ("format_result", "sum, 5", "sum=5"),
            ("filter_evens", "1, 2, 3, 4, 5, 6", "[2, 4, 6]"),
            ("uppercase", "harness", "HARNESS"),
            ("third_char", "harness", "r"),
            ("word_count", "the quick brown fox", "4"),
            ("is_palindrome", "level", "true"),
            ("double_list", "1, 2, 3", "[2, 4, 6]"),
            ("clamp_value", "12, 0, 10", "10"),
            ("reverse_text", "harness", "ssenrah"),
        ];
        for (name, arg, expected) in cases {
            assert_eq!(call(name, arg).as_deref(), Some(expected), "{}", name);
        }
    }

    #[test]
    fn unknown_tools_and_bad_arguments_return_none() {
        assert!(call("no_such_tool", "1").is_none());
        assert!(call("add", "2").is_none());
        assert!(call("clamp_value", "12").is_none());
        assert!(call("third_char", "ab").is_none());
        assert!(call("format_result", "sum").is_none());
    }

    #[test]
    fn call_lines_are_parsed_from_noise() {
        let raw = "thinking...\nCALL|add|2 and 3\n done";
        assert_eq!(
            parse_call(raw),
            Some(("add".to_string(), "2 and 3".to_string()))
        );
        assert!(parse_call("no call here").is_none());
        assert!(parse_call("CALL|add|").is_none());
    }

    #[test]
    fn catalogue_lists_every_tool_with_its_example() {
        let text = catalogue();
        for tool in TOOLS {
            assert!(text.contains(tool.name), "{}", tool.name);
            assert!(text.contains(tool.example), "{}", tool.example);
        }
    }
}
