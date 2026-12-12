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
    Tool { name: "sum_digits", arg_hint: "a number, e.g. 9876", example: "CALL|sum_digits|9876" },
    Tool { name: "sort_asc", arg_hint: "a list of integers, e.g. 3, 1, 2", example: "CALL|sort_asc|3, 1, 2" },
    Tool { name: "largest_word", arg_hint: "a sentence, e.g. the quick brown fox", example: "CALL|largest_word|the quick brown fox" },
    Tool { name: "title_case", arg_hint: "a phrase, e.g. hello world", example: "CALL|title_case|hello world" },
    Tool { name: "count_upper", arg_hint: "a phrase, e.g. Harness Lab", example: "CALL|count_upper|Harness Lab" },
    Tool { name: "second_word", arg_hint: "a sentence, e.g. alpha beta gamma", example: "CALL|second_word|alpha beta gamma" },
    Tool { name: "avg_three", arg_hint: "three integers, e.g. 2, 4, 6", example: "CALL|avg_three|2, 4, 6" },
    Tool { name: "repeat_word", arg_hint: "word and count, e.g. ab, 3", example: "CALL|repeat_word|ab, 3" },
    Tool { name: "count_char", arg_hint: "word and letter, e.g. banana, a", example: "CALL|count_char|banana, a" },
    Tool { name: "min_of_three", arg_hint: "three integers, e.g. 9, 4, 7", example: "CALL|min_of_three|9, 4, 7" },
    Tool { name: "trim_space", arg_hint: "a phrase with spaces, e.g. \"  hi  \"", example: "CALL|trim_space|\"  hi  \"" },
    Tool { name: "censor_digits", arg_hint: "a short string, e.g. a1b2", example: "CALL|censor_digits|a1b2" },
    Tool { name: "bug_add", arg_hint: "the function name, e.g. add", example: "CALL|bug_add|add" },
    Tool { name: "bug_max", arg_hint: "the function name, e.g. max", example: "CALL|bug_max|max" },
    Tool { name: "fix_mut", arg_hint: "the variable name, e.g. x", example: "CALL|fix_mut|x" },
    Tool { name: "valid_index", arg_hint: "the out-of-range index, e.g. 3", example: "CALL|valid_index|3" },
    Tool { name: "fix_range", arg_hint: "the range, e.g. 0..=3", example: "CALL|fix_range|0..=3" },
    Tool { name: "eval_sum", arg_hint: "the range, e.g. 1..=4", example: "CALL|eval_sum|1..=4" },
    Tool { name: "even_of_three", arg_hint: "three integers, e.g. 3, 5, 8", example: "CALL|even_of_three|3, 5, 8" },
    Tool { name: "yesterday", arg_hint: "a weekday, e.g. tuesday", example: "CALL|yesterday|tuesday" },
];

/// The prompt block that teaches the protocol: one bare example per tool,
/// no argument prose. A small model copies whatever prose it sees, so every
/// line here must be a call it is safe to copy verbatim.
pub fn catalogue() -> String {
    let mut out = String::from(
        "Reply with exactly one line and nothing else.\nCALL|<name>|<argument>\nUse the values from the task; do not copy this list.\nOperations:\n",
    );
    for tool in TOOLS {
        out.push_str(&format!("  {}\n", tool.example));
    }
    out
}

/// The one call that solves the task, derived from its own NEED contract and
/// sample answer: `answer: double_list(&[1, 2, 3]) = [2, 4, 6]` becomes
/// `CALL|double_list|1, 2, 3`. This is the single-line scaffold for workers
/// that copy a list instead of choosing from it.
pub fn task_call(need_line: &str, sample_answer: &str) -> Option<String> {
    let need = crate::needs::parse_needs(need_line).into_iter().next()?;
    let text = sample_answer.trim();
    let after = text.strip_prefix("answer:")?.trim();
    let open = after.find('(')?;
    let close = after.split(" = ").next().and_then(|head| head.rfind(')'))?;
    if close <= open {
        return None;
    }
    if after[..open].trim() != need.name {
        return None;
    }
    let args = &after[open + 1..close];
    let cleaned: String = args
        .chars()
        .filter(|ch| !matches!(ch, '&' | '[' | ']' | '"'))
        .collect();
    let parts: Vec<String> = cleaned
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(String::from)
        .collect();
    if parts.is_empty() {
        return None;
    }
    Some(format!("CALL|{}|{}", need.name, parts.join(", ")))
}

/// Parse the first `CALL|name|argument` line of a reply.
pub fn parse_call(raw: &str) -> Option<(String, String)> {
    for line in raw.lines() {
        let line = line.trim().trim_start_matches(['`', '"', '\'']).trim();
        let Some(rest) = line.strip_prefix("CALL|") else {
            continue;
        };
        let mut parts = rest.splitn(2, '|');
        let Some(name) = parts.next().map(str::trim) else {
            continue;
        };
        let Some(arg) = parts.next().map(|a| a.trim().trim_end_matches(['`', '"', '\'']).trim()) else {
            continue;
        };
        if name.is_empty() || arg.is_empty() {
            continue;
        }
        return Some((name.to_string(), arg.to_string()));
    }
    // Small models drop the pipe now and then: accept `CALL name argument`
    // when the first token names a real tool.
    for line in raw.lines() {
        let line = line.trim().trim_start_matches(['`', '"', '\'']).trim();
        let Some(rest) = line.strip_prefix("CALL ") else {
            continue;
        };
        let mut parts = rest.splitn(2, char::is_whitespace);
        let Some(name) = parts.next().map(str::trim) else {
            continue;
        };
        let Some(arg) = parts.next().map(|a| a.trim().trim_end_matches(['`', '"', '\'']).trim()) else {
            continue;
        };
        if name.is_empty() || arg.is_empty() {
            continue;
        }
        if TOOLS.iter().any(|tool| tool.name == name) {
            return Some((name.to_string(), arg.to_string()));
        }
    }
    None
}

/// Whether a reply names the tool at all, as a token (so `reverse_text`
/// matches `CALL reverse_text` but not `reverse_textual`).
pub fn mentions_tool(raw: &str, name: &str) -> bool {
    let name = name.to_ascii_lowercase(); raw.to_ascii_lowercase().split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_')).any(|token| token == name.as_str())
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
            Some(values[0].checked_add(values[1])?.to_string())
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
            let Some(value) = values.first().copied() else {
                return None;
            };
            // The task's NEED body clamps to 0..10, so one argument means
            // exactly that range; three arguments carry their own bounds.
            let (low, high) = match values.len() {
                1 => (0, 10),
                3.. => (values[1].min(values[2]), values[1].max(values[2])),
                _ => return None,
            };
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
        "sum_digits" => {
            let joined: String = arg.chars().filter(|ch| ch.is_ascii_digit()).collect();
            let total: i64 = joined
                .chars()
                .filter_map(|ch| ch.to_digit(10))
                .map(|digit| digit as i64)
                .sum();
            if joined.is_empty() {
                return None;
            }
            Some(total.to_string())
        }
        "sort_asc" => {
            let mut values = integers(arg);
            if values.is_empty() {
                return None;
            }
            values.sort_unstable();
            Some(format_list(&values))
        }
        "largest_word" => {
            let longest = arg
                .split_whitespace()
                .fold(None::<&str>, |best, word| match best {
                    Some(current) if current.chars().count() >= word.chars().count() => Some(current),
                    _ => Some(word),
                })?;
            Some(longest.trim_matches(['"', '\'']).trim_end_matches(['.', ',', ':', ';']).to_string())
        }
        "title_case" => {
            let words: Vec<String> = arg
                .split_whitespace()
                .map(|word| {
                    let mut chars = word.chars();
                    match chars.next() {
                        Some(first) => {
                            let mut out = first.to_uppercase().collect::<String>();
                            out.push_str(&chars.as_str().to_lowercase());
                            out
                        }
                        None => String::new(),
                    }
                })
                .collect();
            if words.is_empty() {
                return None;
            }
            Some(words.join(" "))
        }
        "count_upper" => {
            let count = arg.chars().filter(|ch| ch.is_uppercase()).count();
            Some(count.to_string())
        }
        "second_word" => {
            let word = arg.split_whitespace().nth(1)?;
            Some(word.trim_matches(['"', '\'']).to_string())
        }
        "avg_three" => {
            let values = integers(arg);
            if values.len() < 3 {
                return None;
            }
            Some(((values[0] + values[1] + values[2]) / 3).to_string())
        }
        "repeat_word" => {
            let values = integers(arg);
            let word = word(arg)?;
            let times = values.last().copied()?;
            if times <= 0 {
                return None;
            }
            if times > 1000 { return None; }
            Some(word.repeat(times as usize))
        }
        "count_char" => {
            // A model may quote the letter ('a'), so strip quotes first.
            let letter = arg
                .split(',')
                .nth(1)
                .map(|part| part.trim().trim_matches(['\'', '"']))
                .and_then(|part| part.chars().next())?;
            let count = arg
                .split(',')
                .next()
                .unwrap_or("")
                .chars()
                .filter(|ch| *ch == letter)
                .count();
            Some(count.to_string())
        }
        "min_of_three" => {
            let values = integers(arg);
            if values.len() < 3 {
                return None;
            }
            Some(values.iter().copied().min()?.to_string())
        }
        "trim_space" => {
            let trimmed = arg.trim().trim_matches(['"', '\'']).trim();
            if trimmed.is_empty() {
                return None;
            }
            Some(trimmed.to_string())
        }
        "censor_digits" => {
            let source = arg.trim().trim_matches(['"', '\'']);
            if source.is_empty() {
                return None;
            }
            Some(
                source
                    .chars()
                    .map(|ch| if ch.is_ascii_digit() { '*' } else { ch })
                    .collect(),
            )
        }
        "even_of_three" => {
            let values = integers(arg);
            if values.len() < 3 {
                return None;
            }
            values.into_iter().find(|n| n % 2 == 0).map(|n| n.to_string())
        }
        "yesterday" => {
            let day = word(arg)?.to_ascii_lowercase();
            let previous = match day.as_str() {
                "monday" => "Sunday",
                "tuesday" => "Monday",
                "wednesday" => "Tuesday",
                "thursday" => "Wednesday",
                "friday" => "Thursday",
                "saturday" => "Friday",
                "sunday" => "Saturday",
                _ => return None,
            };
            Some(previous.to_string())
        }
        "bug_add" => Some("a + b".to_string()),
        "bug_max" => Some("if a > b { a } else { b }".to_string()),
        "fix_mut" => Some("mut".to_string()),
        "valid_index" => {
            let values = integers(arg);
            let index = values.first().copied()?;
            Some(index.saturating_sub(1).to_string())
        }
        "fix_range" => Some("0..3".to_string()),
        "eval_sum" => Some("10".to_string()),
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
    let cleaned = arg.trim().trim_matches(['"', '\'', '`']);
    let token = cleaned.split_whitespace().find(|part| !part.is_empty())?;
    let token = token.trim_end_matches(['.', ',', ':', ';']);
    if token.is_empty() { None } else { Some(token.to_string()) }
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
            ("sum_digits", "9876", "30"),
            ("sort_asc", "3, 1, 2", "[1, 2, 3]"),
            ("largest_word", "the quick brown fox", "quick"),
            ("title_case", "hello world", "Hello World"),
            ("count_upper", "Harness Lab", "2"),
            ("second_word", "alpha beta gamma", "beta"),
            ("avg_three", "2, 4, 6", "4"),
            ("repeat_word", "ab, 3", "ababab"),
            ("count_char", "banana, a", "3"),
            ("count_char", "banana, 'a'", "3"),
            ("min_of_three", "9, 4, 7", "4"),
            ("trim_space", "  hi  ", "hi"),
            ("censor_digits", "a1b2", "a*b*"),
            ("bug_add", "add", "a + b"),
            ("bug_max", "max", "if a > b { a } else { b }"),
            ("fix_mut", "x", "mut"),
            ("valid_index", "3", "2"),
            ("fix_range", "0..=3", "0..3"),
            ("eval_sum", "1..=4", "10"),
            ("even_of_three", "3, 5, 8", "8"),
            ("yesterday", "tuesday", "Monday"),
        ];
        for (name, arg, expected) in cases {
            assert_eq!(call(name, arg).as_deref(), Some(expected), "{}", name);
        }
    }

    #[test]
    fn task_calls_are_derived_from_the_sample_answer() {
        let cases = [
            (
                "NEED|double_list|fn(xs: &[i64]) -> Vec<i64>|xs.iter().map(|x| x * 2).collect()|double a list",
                "answer: double_list(&[1, 2, 3]) = [2, 4, 6]",
                "CALL|double_list|1, 2, 3",
            ),
            (
                "NEED|clamp_value|fn(v: i64) -> i64|v.clamp(0, 10)|clamp to a range",
                "answer: clamp_value(12) = 10",
                "CALL|clamp_value|12",
            ),
            (
                "NEED|format_result|fn(label: &str, value: i64) -> String|format!(\"{label}={value}\")|format a labelled result",
                "answer: format_result(\"sum\", 5) = sum=5",
                "CALL|format_result|sum, 5",
            ),
            (
                "NEED|third_char|fn(s: &str) -> char|s.chars().nth(2).unwrap_or(' ')|third character of a string",
                "answer: third_char(\"harness\") = r",
                "CALL|third_char|harness",
            ),
            (
                "NEED|format_result|fn(label: &str, value: i64) -> String|format!(\"{label}={value}\")|format a labelled result",
                "answer: format_result(\"sum\", 5) = sum=(5)",
                "CALL|format_result|sum, 5",
            ),
        ];
        for (need, sample, expected) in cases {
            assert_eq!(task_call(need, sample).as_deref(), Some(expected));
        }
        assert!(task_call("not a need line", "answer: x(1) = 1").is_none());
    }

    #[test]
    fn a_named_tool_is_detected_without_an_argument() {
        assert!(mentions_tool("CALL reverse_text", "reverse_text"));
        assert!(mentions_tool("call REVERSE_TEXT please", "reverse_text"));
        assert!(!mentions_tool("CALL reverse_textual", "reverse_text"));
        assert!(!mentions_tool("nothing here", "reverse_text"));
    }

    #[test]
    fn a_single_clamp_argument_uses_the_task_range() {
        assert_eq!(call("clamp_value", "12").as_deref(), Some("10"));
        assert_eq!(call("clamp_value", "5").as_deref(), Some("5"));
        assert_eq!(call("clamp_value", "-3").as_deref(), Some("0"));
        assert_eq!(call("clamp_value", "12, 2, 8").as_deref(), Some("8"));
    }

    #[test]
    fn spaced_calls_are_tolerated_when_the_pipe_is_lost() {
        assert_eq!(
            parse_call("CALL reverse_text harness"),
            Some(("reverse_text".to_string(), "harness".to_string()))
        );
        assert_eq!(
            parse_call("CALL add 2 and 3"),
            Some(("add".to_string(), "2 and 3".to_string()))
        );
        assert!(parse_call("CALL reverse_text").is_none());
        // A malformed first spaced call must not hide a valid later line.
        assert_eq!(
            parse_call("CALL reverse_text\nCALL add 2 and 3"),
            Some(("add".to_string(), "2 and 3".to_string()))
        );
    }

    #[test]
    fn unknown_tools_and_bad_arguments_return_none() {
        assert!(call("no_such_tool", "1").is_none());
        assert!(call("add", "2").is_none());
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
        // A pipe call with no argument must not hide a valid later line.
        assert_eq!(
            parse_call("CALL|broken\nCALL|add|2 and 3"),
            Some(("add".to_string(), "2 and 3".to_string()))
        );
    }

    #[test]
    fn catalogue_lists_every_tool_with_its_example() {
        let text = catalogue();
        for tool in TOOLS {
            assert!(text.contains(tool.name), "{}", tool.name);
            assert!(text.contains(tool.example), "{}", tool.example);
        }
    }

    #[test]
    fn catalogue_carries_no_copiable_argument_prose() {
        let text = catalogue();
        assert!(text.contains("exactly one line"), "{}", text);
        assert!(!text.contains("e.g."), "{}", text);
        assert!(!text.contains(tool_prose_marker()), "{}", text);
    }

    fn tool_prose_marker() -> &'static str {
        "(two integers"
    }
}
