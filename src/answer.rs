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
        let line = line.trim();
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
            || lower.contains("summary");
        if echoed || !candidate.chars().any(|ch| ch.is_ascii_digit()) {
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
    fn extracts_labelled_results() {
        assert_eq!(extract_result("Sum = 5"), Some("Sum = 5".into()));
        assert_eq!(extract_result("final: sum=5"), Some("final: sum=5".into()));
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
    fn ignores_echoed_tasks_and_empty_answers() {
        assert_eq!(extract_result("Task: add two integers and report the sum"), None);
        assert_eq!(extract_result(""), None);
        assert!(!has_result("Task: uppercase the string harness"));
        assert!(has_result("sum=5"));
    }
}
