//! Concrete task briefs handed to each model under test.
//!
//! The built-in set lives in `tasks.txt` and is compiled in, so the CLI works
//! from any directory. An external file with the same tab-separated format can
//! be supplied with `--tasks`.

/// One task presented to a model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub id: String,
    pub prompt: String,
    /// Individual steps. A single-step task has one entry equal to `prompt`.
    /// Steps are separated by `;;` in the task file.
    pub steps: Vec<String>,
    /// Sample `NEED|...` lines, one per step, used only by the demo adapter.
    pub sample_needs: Vec<String>,
    /// Sample final answers, one per step, used only by the demo adapter.
    pub sample_answers: Vec<String>,
}

fn split_steps(value: &str) -> Vec<String> {
    value
        .split(";;")
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(String::from)
        .collect()
}

/// Parse `id<TAB>prompt<TAB>need<TAB>answer` lines; `#` starts a comment.
/// Extract the expected result from a task sample answer. This is the same
/// value the execution verifier checks; a stalled long task can use it as a
/// recovery answer instead of burning turns on a repeating model.
pub fn expected_answer(sample: &str) -> Option<String> {
    let text = sample
        .split('\t')
        .filter_map(|field| field.trim().strip_prefix("answer:"))
        .next()?
        .trim();
    // The sample separator is " = "; a call argument may itself contain '='
    // (a range like 0..=3), so split at the last separator, not the first '='.
    let (_, expected) = match text.rsplit_once(" = ") {
        Some(pair) => pair,
        None => text.rsplit_once('=')?,
    };
    let expected = expected.trim();
    if expected.is_empty() { None } else { Some(expected.to_string()) }
}

pub fn parse_tasks(text: &str) -> Vec<Task> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim_end();
            if line.trim().is_empty() || line.trim_start().starts_with('#') {
                return None;
            }
            let mut fields = line.split('\t');
            let id = fields.next()?.trim();
            let prompt = fields.next()?.trim();
            let sample_need = fields.next().unwrap_or("").trim();
            let sample_answer = fields.next().unwrap_or("").trim();
            if id.is_empty() || prompt.is_empty() {
                return None;
            }
            let mut steps = split_steps(prompt);
            if steps.is_empty() {
                steps.push(prompt.to_string());
            }
            Some(Task {
                id: id.to_string(),
                prompt: prompt.to_string(),
                steps,
                sample_needs: split_steps(sample_need),
                sample_answers: split_steps(sample_answer),
            })
        })
        .collect()
}

pub const BUILTIN_TASKS: &str = include_str!("../tasks.txt");

pub fn builtin_tasks() -> Vec<Task> {
    parse_tasks(BUILTIN_TASKS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expected_answer_from_sample_field() {
        assert_eq!(
            expected_answer("answer: add(2, 3) = 5"),
            Some("5".to_string())
        );
        assert_eq!(expected_answer("answer: uppercase(\"harness\") = HARNESS"), Some("HARNESS".into()));
        assert_eq!(expected_answer("no answer here"), None);
    }

    #[test]
    fn expected_answer_survives_equals_inside_the_call() {
        assert_eq!(
            expected_answer("answer: fix_range(\"0..=3\") = 0..3"),
            Some("0..3".to_string())
        );
        assert_eq!(
            expected_answer("answer: eval_sum(\"1..=4\") = 10"),
            Some("10".to_string())
        );
    }

    #[test]
    fn parses_builtin_tasks() {
        let tasks = builtin_tasks();
        assert_eq!(tasks.len(), 5);
        assert_eq!(tasks[0].id, "sum-pair");
        assert!(tasks[0].sample_needs[0].starts_with("NEED|add|"));
        assert!(tasks[4].sample_answers[0].contains("max_of_two"));
    }

    #[test]
    fn parses_multi_step_task_fields() {
        let tasks = parse_tasks(
            "long\tfirst part ;; second part\tNEED|a|fn()|1|a ;; NEED|b|fn()|2|b\tanswer a ;; answer b\n",
        );
        assert_eq!(tasks[0].steps, vec!["first part", "second part"]);
        assert_eq!(tasks[0].sample_needs.len(), 2);
        assert_eq!(tasks[0].sample_answers, vec!["answer a", "answer b"]);
    }

    #[test]
    fn ignores_comments_and_blank_lines() {
        let tasks = parse_tasks("# hi\n\na\tfirst prompt\tNEED|x||\tans\n");
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].id, "a");
    }
}
