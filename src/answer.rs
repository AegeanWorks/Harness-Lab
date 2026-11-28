//! PURE helpers for extracting a structured final result from an unstructured
//! model answer. Derived from the AI review "capability exists but response
//! is unstructured".

/// Pull a labelled result or a numeric conclusion out of prose.
pub fn extract_result(raw: &str) -> Option<String> {
    for line in raw.lines() {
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
    fn ignores_echoed_tasks_and_empty_answers() {
        assert_eq!(extract_result("Task: add two integers and report the sum"), None);
        assert_eq!(extract_result(""), None);
        assert!(!has_result("Task: uppercase the string harness"));
        assert!(has_result("sum=5"));
    }
}
