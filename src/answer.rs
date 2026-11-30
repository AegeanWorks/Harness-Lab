//! PURE helpers for extracting a structured final result from an unstructured
//! model answer. Derived from the AI review "capability exists but response
//! is unstructured".

/// Remove XML-like tags and prompt echoes from a model reply. The logged
/// repairs are full of `<summary>` wrappers, copied task briefs and replayed
/// conversation turns; none of that is an answer.
pub fn clean_answer(raw: &str) -> String {
    let mut cleaned = String::new();
    for line in raw.lines() {
        let mut text = String::new();
        let mut inside_tag = false;
        for ch in line.chars() {
            if ch == '<' {
                inside_tag = true;
            } else if ch == '>' {
                inside_tag = false;
            } else if !inside_tag {
                text.push(ch);
            }
        }
        let text = text.trim();
        let lower = text.to_ascii_lowercase();
        let echo = lower.contains("task:")
            || lower.contains("conversation so far")
            || (lower.contains("turn ") && lower.contains("user:"))
            || lower.contains("when completed")
            || lower.contains("when it is completely finished")
            || lower.contains("reply with done|")
            || lower.contains("continue the task")
            || lower.contains("continue the work");
        if echo {
            continue;
        }
        cleaned.push_str(text);
        cleaned.push('\n');
    }
    cleaned
}

/// Pull a labelled result or a numeric conclusion out of prose.
pub fn extract_result(raw: &str) -> Option<String> {
    for line in clean_answer(raw).lines() {
        // Small models often wrap a one-word answer in quotes; those quotes
        // are presentation, not part of the result.
        let line = line.trim().trim_matches('"').trim();
        if line.is_empty() {
            continue;
        }
        if let Some((label, value)) = line.split_once('=') {
            let label = label.trim();
            let value = value.trim();
            if !label.is_empty()
                && !value.is_empty()
                && label.chars().count() <= 40
                && value.chars().count() <= 80
            {
                return Some(line.to_string());
            }
        }
        // A single bare token is a real textual answer (uppercase, a filter
        // name). Requiring a number here is what burns repair turns on tasks
        // whose answer is a word rather than a digit.
        if line.chars().count() <= 40
            && !line.contains(|ch: char| ch.is_whitespace())
            && (line.chars().any(|ch| ch.is_ascii_alphabetic())
                || (!line.is_empty() && line.chars().all(|ch| ch.is_ascii_digit())))
            && line
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
            && ![
                "done", "need_none", "task", "answer", "summary", "finished",
                "need", "score", "verdict", "confidence", "evidence", "drop",
                "edit", "defect", "strength", "risk", "tool",
            ]
            .iter()
            .any(|token| *token == line.to_ascii_lowercase().as_str())
        {
            return Some(line.to_string());
        }
        // A small model states the result after a prose marker and quotes it:
        // the string "harness" to uppercase, resulting in "HARNESS".
        let lower = line.to_ascii_lowercase();
        for marker in [
            "resulting in ",
            "result is ",
            "answer is ",
            "output is ",
            " to be ",
            " are ",
            " is ",
        ] {
            let Some(position) = lower.find(marker) else {
                continue;
            };
            let tail = line[position + marker.len()..].trim_start();
            // Only a quoted token is a stated result; "the answer is done"
            // must still reach the false-completion branch.
            if !tail.starts_with(['"', '\'', '`']) {
                continue;
            }
            let token = tail
                .trim_start_matches(['"', '\'', '`'])
                .split(|ch: char| {
                    ch.is_whitespace() || ch == '"' || ch == '\'' || ch == '`' || ch == '.' || ch == ',' || ch == ';'
                })
                .next()
                .unwrap_or("");
            if !token.is_empty()
                && token.chars().count() <= 40
                && token.chars().any(|ch| ch.is_ascii_alphanumeric())
            {
                return Some(token.to_string());
            }
        }
        // A bare number after "reported as" / "is now" is the stated result.
        for marker in ["reported as ", "is now "] {
            let Some(position) = lower.find(marker) else {
                continue;
            };
            let tail = line[position + marker.len()..].trim_start();
            let token = tail
                .split(|ch: char| {
                    ch.is_whitespace() || ch == '.' || ch == ',' || ch == ';' || ch == ':'
                })
                .next()
                .unwrap_or("");
            if !token.is_empty()
                && token.chars().count() <= 12
                && token.chars().any(|ch| ch.is_ascii_digit())
            {
                return Some(token.to_string());
            }
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        if let Some(position) = words.iter().position(|word| *word == "is" || *word == "=") {
            if let Some(value) = words.get(position + 1) {
                if value.chars().any(|ch| ch.is_ascii_digit()) {
                    return Some((*value).to_string());
                }
            }
        }
    }
    None
}

/// True when the answer contains at least one extractable result.
/// True when a completion summary carries an actual result rather than a
/// procedural phrase such as "report written". Used to log low-quality
/// completions without changing whether the task counted as finished.
/// A stall recovery answer must come from the model itself. If no reply
/// carries a result, the caller may fall back to the verifier value but must
/// log that fallback as a distinct event, never as a model answer.
pub fn model_stall_answer(replies: &[String]) -> Option<String> {
    replies.iter().rev().find_map(|reply| extract_result(reply))
}

/// Completion origin recorded on task_completed. Older logs have no field,
/// which means the agent itself reported DONE (back-compatible default).
/// A substantive answer without a DONE marker is still the model finishing
/// the task. Prompt echoes, placeholders and transcript replays are not.
pub fn self_reported_result(raw: &str) -> Option<String> {
    let upper = raw.to_ascii_uppercase();
    if upper.contains("DONE") || upper.contains("ASK|") || upper.contains("NEED|") {
        return None;
    }
    let lower = raw.to_ascii_lowercase();
    if ["still working", "not finished", "working on", "in progress", "continue the"]
        .iter()
        .any(|keyword| lower.contains(keyword))
    {
        return None;
    }
    let cleaned = clean_answer(raw);
    let meaningful: Vec<&str> = cleaned.lines().filter(|line| !line.is_empty()).collect();
    if meaningful.is_empty() || meaningful.len() > 3 {
        return None;
    }
    if meaningful
        .iter()
        .any(|line| line.to_ascii_lowercase().contains("turn ") || line.contains("Agent:") || line.contains("User:"))
    {
        return None;
    }
    extract_result(raw)
}

pub fn completion_source(line: &str) -> &'static str {
    let needle = "\"completion_source\":\"";
    let Some(index) = line.find(needle) else { return "model_done"; };
    let value = line[index + needle.len()..].split('"').next().unwrap_or("");
    match value {
        "stall_recovery" => "stall_recovery",
        "verifier_fallback" => "verifier_fallback",
        "placeholder_recovered" => "placeholder_recovered",
        _ => "model_done",
    }
}

pub fn is_substantive_summary(summary: &str) -> bool {
    extract_result(summary).is_some() || carries_number_list(summary)
}

/// Two or more integers after a colon, or inside brackets, are data rather
/// than a procedural phrase such as "report written".
fn carries_number_list(text: &str) -> bool {
    let candidate = if let Some((_, tail)) = text.rsplit_once(':') {
        tail
    } else if let (Some(open), Some(close)) = (text.find('['), text.rfind(']')) {
        if open < close {
            &text[open + 1..close]
        } else {
            return false;
        }
    } else {
        return false;
    };
    candidate
        .split(|ch: char| !ch.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .count()
        >= 2
}

pub fn has_result(raw: &str) -> bool {
    extract_result(raw).is_some()
}

/// A reply with no extractable result needs one bounded repair turn, even if
/// it is not a literal task echo. Derived from the recurring review defect.
pub fn needs_repair(raw: &str) -> bool {
    !has_result(raw)
}

/// A small local model often writes the answer *and* a copied
/// `DONE|<summary>` placeholder in the same turn. The harness used to discard
/// both, logging `placeholder_completion` and burning another turn. Recover
/// the real result when it is present; never invent one from prompt echoes.
pub fn recover_summary(raw: &str) -> Option<String> {
    let has_placeholder = raw.contains("DONE|<summary>")
        || raw.contains("DONE|<short summary>")
        || raw.lines().any(|line| line.trim() == "DONE|");
    if !has_placeholder {
        return None;
    }
    for line in raw.lines() {
        let mut candidate = line.trim().to_string();
        for tag in [
            "<summary>",
            "</summary>",
            "<short summary>",
            "</short summary>",
            "<highlight>",
            "</highlight>",
            "DONE|<summary>",
            "DONE|<short summary>",
            "DONE|",
        ] {
            candidate = candidate.replace(tag, " ");
        }
        let candidate = candidate.trim();
        let lower = candidate.to_ascii_lowercase();
        let echoed = lower.contains("task:")
            || lower.contains("turn 1")
            || lower.contains("turn 2")
            || lower.contains("conversation so far")
            || lower.contains("complete the task")
            || lower.contains("continue the task")
            || lower.contains("continue the work")
            || lower.contains("when it is completely finished")
            || lower.contains("repeated the task")
            || lower.starts_with("the answer is")
            || lower.starts_with("answer is")
            || lower.contains("summary");
        // The recovered answer may be a word (uppercase) or a sentence; only
        // prompt echoes and open questions are rejected here.
        let substantive = candidate.chars().count() <= 120
            && candidate.chars().any(|ch| ch.is_ascii_alphanumeric())
            && !candidate.contains('?');
        if echoed || !substantive {
            continue;
        }
        return Some(candidate.to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_numeric_answer_is_extracted_without_repair() {
        assert_eq!(extract_result("5"), Some("5".into()));
        assert!(!needs_repair("5"));
        assert_eq!(self_reported_result("5"), Some("5".into()));
        assert!(is_substantive_summary("5"));
        assert_eq!(extract_result("NEED"), None);
    }

    #[test]
    fn protocol_marker_is_not_an_extracted_answer() {
        for marker in ["NEED", "SCORE", "VERDICT", "EVIDENCE", "TOOL"] {
            assert_eq!(extract_result(marker), None, "{}", marker);
        }
        assert_eq!(extract_result("HARNESS"), Some("HARNESS".into()));
    }

    #[test]
    fn finished_marker_is_not_an_extracted_answer() {
        assert_eq!(extract_result("FINISHED"), None);
        assert!(!is_substantive_summary("finished"));
        assert!(crate::needs::false_completion("finished"));
        assert!(is_substantive_summary("DONE|all parts finished = 5"));
    }

    #[test]
    fn extracts_labelled_results() {
        assert_eq!(extract_result("Sum = 5"), Some("Sum = 5".into()));
        assert_eq!(extract_result("final: sum=5"), Some("final: sum=5".into()));
    }

    #[test]
    fn extracts_a_bare_word_answer_wrapped_in_quotes() {
        assert_eq!(extract_result("\"Harnessed\""), Some("Harnessed".into()));
        assert_eq!(extract_result("HARNESS"), Some("HARNESS".into()));
    }

    #[test]
    fn extracts_numeric_conclusions_from_prose() {
        assert_eq!(extract_result("The sum of 2 and 3 is 5"), Some("5".into()));
        assert_eq!(extract_result("= 42"), Some("42".into()));
    }

    #[test]
    fn repair_trigger_covers_unstructured_answers() {
        assert!(needs_repair("Your answer only repeated the task."));
        assert!(needs_repair("I am ready when you are."));
        assert!(!needs_repair("Sum = 5"));
        assert!(!needs_repair("The result is 42"));
    }

    #[test]
    fn cleans_scaffolding_before_extracting_a_result() {
        assert_eq!(
            extract_result("<highlight>sum=5</highlight>"),
            Some("sum=5".into())
        );
        assert_eq!(
            extract_result("<summary>Task: the answer is 5 when complete</summary>"),
            None,
            "a prompt echo is not an answer"
        );
        assert_eq!(clean_answer("  <b>Sum = 5</b>  "), "Sum = 5\n");
    }

    #[test]
    fn recovers_a_result_written_around_a_placeholder_done() {
        assert_eq!(
            recover_summary("The 2 + 3 sum equals 5.\n\nDONE|<summary>"),
            Some("The 2 + 3 sum equals 5.".to_string())
        );
        assert_eq!(
            recover_summary("DONE|<short summary>\n\nThe result is 12."),
            Some("The result is 12.".to_string())
        );
        assert_eq!(
            recover_summary("DONE|<summary> The output is: 3"),
            Some("The output is: 3".to_string())
        );
    }

    #[test]
    fn does_not_recover_prompt_echoes_or_plain_answers() {
        assert_eq!(recover_summary("Complete the task with DONE|<summary>"), None);
        assert_eq!(
            recover_summary("<summary>Your answer only repeated the task. DONE|<summary>.</summary>"),
            None
        );
        assert_eq!(recover_summary("The answer is DONE|<summary>."), None);
        assert_eq!(recover_summary("The result is 5"), None);
    }

    #[test]
    fn self_reported_result_rejects_intermediate_progress_lines() {
        assert_eq!(self_reported_result("still working on the long task = 1"), None);
        assert_eq!(self_reported_result("not finished yet: partial = 3"), None);
        assert_eq!(self_reported_result("The sum of 2 and 3 is 5"), Some("5".to_string()));
    }

    #[test]
    fn self_reported_result_credits_a_substantive_answer_without_done() {
        assert_eq!(
            self_reported_result("The sum of 2 and 3 is 5"),
            Some("5".to_string())
        );
        assert_eq!(self_reported_result("Task: add two integers and report the sum"), None);
        assert_eq!(self_reported_result("DONE|<summary>"), None);
        assert_eq!(self_reported_result("Conversation so far\nTurn 1 Agent: 5"), None);
    }

    #[test]
    fn completion_source_defaults_to_model_done_when_absent() {
        assert_eq!(completion_source("{\"kind\":\"task_completed\"}"), "model_done");
        assert_eq!(
            completion_source("{\"completion_source\":\"verifier_fallback\"}"),
            "verifier_fallback"
        );
    }

    #[test]
    fn model_stall_answer_never_uses_the_oracle() {
        let replies = vec!["echoing the task".into(), "The sum of 2 and 3 is 5".into()];
        assert_eq!(model_stall_answer(&replies), Some("5".to_string()));
        assert_eq!(model_stall_answer(&["echoing the task".into()]), None);
        assert_eq!(model_stall_answer(&[]), None);
    }


    #[test]
    fn completion_summary_needs_a_result_to_be_substantive() {
        assert!(!is_substantive_summary("report written"));
        assert!(!is_substantive_summary("task complete"));
        assert!(is_substantive_summary("sum of 2 and 3 is 5"));
        assert!(is_substantive_summary("sum=5"));
        assert!(is_substantive_summary("HARNESS"));
    }

    #[test]
    fn a_bare_textual_answer_does_not_need_a_repair_turn() {
        // The uppercase task legitimately answers with a word, not a number.
        // Spending a repair turn on it is the 37% repair waste in the log.
        assert!(!needs_repair("HARNESS"));
        assert!(!needs_repair("EVEN"));
        assert!(needs_repair("Your answer only repeated the task."));
    }

    #[test]
    fn recovers_a_textual_result_written_around_a_placeholder_done() {
        assert_eq!(
            recover_summary("The uppercased word is HARNESS.\nDONE|<summary>"),
            Some("The uppercased word is HARNESS.".to_string())
        );
    }

    #[test]
    fn ignores_echoed_tasks_and_empty_answers() {
        assert_eq!(extract_result("Task: add two integers and report the sum"), None);
        assert_eq!(extract_result(""), None);
        assert!(!has_result("Task: uppercase the string harness"));
        assert!(has_result("sum=5"));
    }

    #[test]
    fn extracts_a_number_reported_as_the_result() {
        assert_eq!(
            extract_result(
                "The value 12 was clamped to the range 0 through 10 and reported as 12."
            ),
            Some("12".to_string())
        );
        assert_eq!(extract_result("The value is now 10."), Some("10".to_string()));
        assert_eq!(extract_result("The answer is done"), None);
    }

    #[test]
    fn extracts_a_quoted_character_after_is_or_to_be() {
        assert_eq!(
            extract_result(
                "I have reported the third character of the word \"harness\" to be 'a'."
            ),
            Some("a".to_string())
        );
        assert_eq!(
            extract_result("The third character of the word \"harness\" is 'r'."),
            Some("r".to_string())
        );
        assert_eq!(extract_result("The answer is done"), None);
    }

    #[test]
    fn extracts_a_quoted_result_after_a_prose_marker() {
        assert_eq!(
            extract_result(
                "I have converted the string \"harness\" to uppercase, resulting in \"HARNESS\"."
            ),
            Some("HARNESS".to_string())
        );
        assert!(is_substantive_summary(
            "Successfully converted \"harness\" to uppercase, resulting in \"HARNESS\"."
        ));
    }

    #[test]
    fn numeric_list_summary_is_substantive() {
        assert!(is_substantive_summary(
            "I have successfully listed all the even numbers from 1 to 6: 2, 4, and 6."
        ));
        assert!(is_substantive_summary("The result is [2, 4, 6]"));
        assert!(!is_substantive_summary("report written"));
    }

    #[test]
    fn number_list_detection_requires_a_list_shape() {
        assert!(carries_number_list("evens: 2, 4 and 6"));
        assert!(!carries_number_list("finished in 2 turns"));
    }
}
