//! PURE prompt construction. An agent must see the task and the current
//! harness inventory before it decides what it needs.

use crate::model::TaskBrief;

/// The brief shown to the model. The probe phase teaches the protocol; the
/// answer phase asks only for the final response.
pub fn build_prompt(brief: &TaskBrief) -> String {
    if brief.phase == "blind" {
        return build_blind_prompt(brief);
    }
    if brief.phase == "analyze"
        || brief.phase == "continue"
        || brief.phase == "retry"
        || brief.phase == "repair"
    {
        // These briefs are already complete prompts.
        return brief.prompt.clone();
    }
    let inventory = if brief.available_functions.is_empty() {
        "(none yet)".to_string()
    } else {
        brief.available_functions.join(", ")
    };
    let instruction = if brief.phase == "probe" {
        "Phase: probe\n\
         Say which functions you need. One line per function, using the same\n\
         four fields as this example (function, signature, body, reason):\n\
         NEED|add|fn(a: i64, b: i64) -> i64|a + b|add two integers\n\
         Replace every field with real values; never copy the word 'name'.\n\
         Start your reply with the NEED lines, then explain. If you need nothing,\n\
         write NEED_NONE and say so plainly.\n"
    } else {
        "Phase: answer\n\
         The harness now provides the functions listed above. Give your final answer.\n\
         Do not repeat or restate the task. Reply with only the result,\n\
         labelled when a name is available (for example 'sum=5').\n"
    };
    format!(
        "You are an agent using an evolving harness.\n\
         Task id: {}\n\
         Task: {}\n\
         Available harness functions: {}\n\
         {}\n\
         Reply with plain text only.",
        brief.task_id, brief.prompt, inventory, instruction
    )
}

/// Blind condition: the agent is told nothing about the harness, the protocol
/// or the available functions. It only sees the work.
pub fn build_blind_prompt(brief: &TaskBrief) -> String {
    format!(
        "Solve the following task and reply with plain text.\n\
         Task id: {}\n\
         Task: {}\n",
        brief.task_id, brief.prompt
    )
}

/// Prompt for the AI that judges a blind agent's answer.
pub fn build_analysis_prompt(brief: &TaskBrief, answer: &str) -> String {
    build_analysis_prompt_with_draft(brief, answer, &[])
}

pub fn build_analysis_prompt_with_draft(brief: &TaskBrief, answer: &str, draft: &[String]) -> String {
    build_cold_start_review(brief, answer, draft, "unknown")
}

/// A judge prompt that is complete on first contact: the bridge agent has no
/// memory of earlier waves, so the subject, inventory, task, transcript and
/// evidence draft must all travel in the prompt itself.
pub fn build_cold_start_review(
    brief: &TaskBrief,
    answer: &str,
    draft: &[String],
    model: &str,
) -> String {
    let draft_section = if draft.is_empty() {
        String::new()
    } else {
        format!(
            "\nEvidence-backed draft from the log (verify or correct it):\n{}\n",
            draft.join("\n")
        )
    };
    let inventory = if brief.available_functions.is_empty() {
        "none".to_string()
    } else {
        brief.available_functions.join(", ")
    };
    format!(
        "COLD START: you have no prior conversation or memory. Decide only from the facts below.\n\
         Review subject: model={}, task={}, phase={}, tag={}, conversation={}, step={}/{}\n\
         Harness inventory: {}\n\
         You are the AI JUDGE - the agent the operator is speaking with (hy4 flash free), not the worker agent. Do not solve the task yourself.\n\
         This role is stated here so a cold start needs no human reminder.\n\
         You are reviewing an agent's answer and the harness it used. Be concrete and evidence-backed.\n\
         Task: {}\n\
         Agent answer:\n{}\n{}\
         Reply with these protocol lines; omit a line only when you have nothing to say.\n\
         VERDICT|<accept|reject|revise>|<one sentence reason>\n\
         SCORE|<0-10>|<reason>\n\
         CONFIDENCE|<0-100>\n\
         NEED|<capability>|<why>   (name only; harness recovers a built-in executable contract)\n\
         NEED|<name>|fn(<args>) -> <ret>|<rust body>|<why>   (full executable contract; prefer for new capabilities)\n\
         DROP|<element that should be removed>|<why>\n\
         EDIT|<element>|<new behaviour>|<why>\n\
         DEFECT|<observed behaviour>|<expected behaviour>|<blocker|major|minor>\n\
         STRENGTH|<what works>|<evidence from the answer or log>\n\
         RISK|<what may fail next>|<mitigation>\n\
         EVIDENCE|<log field or observation that supports your review>\n\
         A declared capability without a conforming signature and executable body is withheld, not gained.\n\
         Over the conversation bridge, reply with one JSON line: {{\"type\":\"review\",\"text\":\"<protocol lines>\"}}\n\
         You may add prose after those lines.",
        model,
        brief.task_id,
        brief.phase,
        brief.tag,
        brief.conversation,
        brief.step,
        brief.steps_total,
        inventory,
        brief.prompt,
        answer,
        draft_section
    )
}

/// Strict second-judge brief: the same evidence, but the reply must be one
/// parseable VERDICT line so two independent verdicts can be compared.
pub fn build_second_judge_prompt(
    task: &str,
    answer: &str,
    expected: Option<&str>,
    truth: Option<&str>,
) -> String {
    let verifier = match (expected, truth) {
        (Some(value), Some(verdict)) => format!(
            "Verifier: the expected result is {value}. The verifier judged the worker answer {verdict}. Compare the worker answer with the expected result.\n"
        ),
        (Some(value), None) => format!(
            "Verifier: the expected result is {value}. Compare the worker answer with it.\n"
        ),
        _ => String::new(),
    };
    format!(
        "SECOND OPINION. You are a reviewer, not a solver. Do not answer the task.\n\
         Task: {}\n\
         Worker answer: {}\n\
         {}\
         If the worker answer matches the expected result, reply ACCEPT. If it does not, reply REJECT.\n\
         Reply with exactly one word.\n",
        task, answer, verifier
    )
}

/// A single retry after the model ignored the declaration protocol.
/// Retry prompt for a declaration that tried the protocol but truncated a
/// field. Showing the exact broken line lets a small model fix that line.
pub fn build_malformed_retry_prompt(task: &str, malformed: &str) -> String {
    let sentinel_hint = if malformed.to_ascii_lowercase().contains("need_none") {
        "\n\x20  If you need nothing, write exactly NEED_NONE on its own line."
    } else {
        ""
    };
    format!(
        "Your NEED line was incomplete: {}\n\
         \x20  The protocol is NEED|name|fn(args) -> ret|body|why with all five fields.\n\
         \x20  Task: {}\n\
         \x20  Reply with one complete NEED line.{}\n",
        malformed,
        task,
        sentinel_hint
    )
}

pub fn build_retry_prompt(original_prompt: &str) -> String {
    format!(
        "Your previous reply did not declare any functions.\n\
         Task: {}\n\
         Reply NOW with one NEED line per function you need, using this example:\n\
         NEED|add|fn(a: i64, b: i64) -> i64|a + b|add two integers\n\
         If you truly need nothing, write NEED_NONE.\n",
        original_prompt
    )
}

/// One bounded repair turn after an answer merely restated the task.
/// Escalating repair prompt for long tasks. Repeating the same short prompt
/// after a failed repair produced four identical turns on the real model;
/// the second attempt explicitly tells the agent to stop repeating.
pub fn build_recovery_prompt(task_prompt: &str, attempt: usize) -> String {
    if attempt <= 1 {
        return build_short_answer_prompt(task_prompt);
    }
    format!(
        "Stop repeating the task or the transcript. Task: {}\n\
         \x20  Reply with exactly one final line: DONE|<result>. No other text.\n",
        task_prompt
    )
}

pub fn build_short_answer_prompt(task_prompt: &str) -> String {
    format!(
        "Your answer only repeated the task. Task: {}\n\
         Give ONLY the final result, one short line, no restatement.\n",
        task_prompt
    )
}

/// One long task, continued in the same conversation. The transcript is fed
/// back so the agent can keep working until it reports completion.
pub fn build_continue_prompt(
    task: &str,
    transcript: &[(String, String)],
    keep_last: usize,
    reply_chars: usize,
) -> String {
    let mut out = format!(
        "You are working on this task until it is completely finished.\nTask: {}\n",
        task
    );
    // Local models have small contexts (the docked llama has n_ctx=1024).
    // Resending an unbounded transcript overflows it, so keep only the tail.
    let skip = transcript.len().saturating_sub(keep_last.max(1));
    let visible = &transcript[skip..];
    if !visible.is_empty() {
        out.push_str("\nConversation so far (most recent turns):\n");
        for (turn, (user, reply)) in visible.iter().enumerate() {
            let limit = reply_chars.max(40);
            let short_reply: String = reply.chars().take(limit).collect();
            out.push_str(&format!(
                "Turn {} User: {}\nTurn {} Agent: {}{}\n",
                skip + turn + 1,
                user.chars().take(200).collect::<String>(),
                skip + turn + 1,
                short_reply,
                if reply.chars().count() > limit { " ...[trimmed]" } else { "" }
            ));
        }
    }
    out.push_str(
        "\nContinue the work. When it is completely finished, end with DONE| followed by your own one-line summary of what you completed. Do not copy this sentence.\n",
    );
    out
}

/// Prompt for the helper agent that answers a question raised mid-task.
pub fn build_answer_prompt(task: &str, transcript: &[(String, String)], question: &str) -> String {
    let mut out = format!(
        "You are helping an agent finish a task.\nTask: {}\nQuestion from the working agent: {}\n",
        task, question
    );
    if !transcript.is_empty() {
        out.push_str("\nConversation so far:\n");
        for (turn, (user, reply)) in transcript.iter().enumerate() {
            out.push_str(&format!(
                "Turn {} User: {}\nTurn {} Agent: {}\n",
                turn + 1,
                user,
                turn + 1,
                reply
            ));
        }
    }
    out.push_str("\nAnswer the question directly and briefly, then stop.\n");
    out
}

/// Bound a rendered prompt to a character budget. Keeps the task/instruction
/// head and the most recent transcript tail, marking the dropped middle.
pub fn cap_prompt(prompt: &str, max_chars: usize) -> (String, bool) {
    let count = prompt.chars().count();
    if max_chars == 0 || count <= max_chars {
        return (prompt.to_string(), false);
    }
    let head_chars = max_chars / 3;
    let tail_chars = max_chars - head_chars;
    let head: String = prompt.chars().take(head_chars).collect();
    let tail: String = prompt.chars().skip(count - tail_chars).collect();
    (format!("{}...[trimmed]...{}", head, tail), true)
}

/// Adapt the turn budget and prompt cap when a model reports context pressure.
/// Pure so it can be tested without a model or filesystem.
pub fn adapt_budget(
    prompt_tokens: u64,
    context_size: u64,
    keep_last: usize,
    prompt_chars: usize,
) -> (usize, usize) {
    let used_pct = if context_size == 0 {
        100
    } else {
        prompt_tokens.saturating_mul(100) / context_size
    };
    if used_pct <= 70 {
        return (keep_last, prompt_chars);
    }
    (
        keep_last.saturating_sub(1).max(1),
        (prompt_chars * 3 / 4).max(2000),
    )
}

/// Instructions appended once per reported defect class. A repeated review
/// must not grow the task prompt without bound (G-023).
const ANTI_ECHO: &str =
    "\nDo not restate the task. Reply with only the final result, one line.";
const LABELLED_RESULT: &str =
    "\nEnd with one labelled result line using the task's label (for example sum: 5, never the words label or value).";

/// Add prompt-level fixes for defects the judge actually reported: an echoed
/// task and an unlabelled or unstructured result. Each instruction is appended
/// at most once, so applying the same review again changes nothing.
pub fn apply_defect_fixes(task_prompt: &str, defects: &[String]) -> (String, bool) {
    let reported = defects.join(" ").to_ascii_lowercase();
    let mut prompt = task_prompt.to_string();
    if reported.contains("echo") && !prompt.contains(ANTI_ECHO.trim()) {
        prompt.push_str(ANTI_ECHO);
    }
    let format_defect = reported.contains("label")
        || reported.contains("unstructured")
        || reported.contains("sentence")
        || reported.contains("format");
    if format_defect && !prompt.contains(LABELLED_RESULT.trim()) {
        prompt.push_str(LABELLED_RESULT);
    }
    let changed = prompt != task_prompt;
    (prompt, changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brief(phase: &str, functions: Vec<String>) -> TaskBrief {
        TaskBrief {
            task_id: "sum-pair".into(),
            prompt: "add two integers".into(),
            available_functions: functions,
            phase: phase.into(),
            tag: String::new(),
            conversation: String::new(),
            step: 0,
            steps_total: 0,
        }
    }

    #[test]
    fn malformed_need_none_retry_teaches_the_exact_sentinel() {
        let text = build_malformed_retry_prompt("add two integers", "NEED_none");
        assert!(text.contains("NEED_NONE"));
        assert!(text.to_ascii_lowercase().contains("if you need nothing"));
    }

    #[test]
    fn malformed_retry_prompt_shows_the_broken_line() {
        let text = build_malformed_retry_prompt(
            "add two integers",
            "NEED|add|fn(a: i64, b: i64) -> i64|",
        );
        assert!(text.contains("NEED|add|fn(a: i64, b: i64) -> i64|"));
        assert!(text.contains("NEED|name|fn(args) -> ret|body|why"));
        assert!(text.contains("add two integers"));
    }

    #[test]
    fn recovery_prompt_escalates_after_a_failed_repair() {
        let first = build_recovery_prompt("add two integers", 1);
        let second = build_recovery_prompt("add two integers", 2);
        assert_ne!(first, second);
        assert!(second.to_ascii_lowercase().contains("stop repeating"));
        assert!(second.contains("DONE|"));
    }

    #[test]
    fn cold_start_review_carries_all_context() {
        let mut b = brief("analyze", vec!["add".into()]);
        b.tag = "after".into();
        b.conversation = "conv-judge".into();
        b.step = 2;
        b.steps_total = 3;
        let text = build_cold_start_review(
            &b,
            "answer: add(2,3)=5",
            &["NEED|add|requested by the docked model".to_string()],
            "llama",
        );
        assert!(text.starts_with("COLD START:"));
        assert!(text.contains("model=llama, task=sum-pair, phase=analyze, tag=after"));
        assert!(text.contains("conversation=conv-judge, step=2/3"));
        assert!(text.contains("Harness inventory: add"));
        assert!(text.contains("NEED|add|requested by the docked model"));
        assert!(text.contains("VERDICT|"));
        assert!(text.contains("You are the AI JUDGE"));
        assert!(text.contains("the agent the operator is speaking with"));
        assert!(text.contains("cold start needs no human reminder"));
        assert!(text.contains("NEED|<name>|fn(<args>) -> <ret>|<rust body>|<why>"));
        assert!(text.contains("\"type\":\"review\""));
    }

    #[test]
    fn defect_fixes_strengthen_only_for_reported_defects() {
        let defects = vec!["echoed task|give a labelled result|major".to_string()];
        let (prompt, changed) = apply_defect_fixes("add two integers", &defects);
        assert!(changed);
        assert!(prompt.contains("Do not restate the task"));
        let (prompt, changed) = apply_defect_fixes("add two integers", &[]);
        assert!(!changed);
        assert_eq!(prompt, "add two integers");
    }

    #[test]
    fn unlabelled_result_defect_adds_an_output_contract() {
        let defects = vec!["result is not labelled|end with one labelled result line|major".to_string()];
        let (prompt, changed) = apply_defect_fixes("add two integers", &defects);
        assert!(changed);
        assert!(prompt.contains("labelled result line"), "{}", prompt);
        assert!(prompt.contains("sum: 5"), "{}", prompt);
    }

    #[test]
    fn bare_sentence_defect_adds_an_output_contract() {
        let defects = vec!["result reported as a bare sentence".to_string()];
        let (prompt, changed) = apply_defect_fixes("add two integers", &defects);
        assert!(changed);
        assert!(prompt.contains("labelled result line"), "{}", prompt);
    }

    #[test]
    fn labelled_result_contract_has_no_copyable_placeholder() {
        let (prompt, changed) = apply_defect_fixes("t", &["missing label".to_string()]);
        assert!(changed);
        assert!(!prompt.contains("<label>"), "{}", prompt);
        assert!(prompt.contains("sum: 5"), "{}", prompt);
    }

    #[test]
    fn repeated_defect_fixes_do_not_grow_the_task_prompt() {
        let defects = vec![
            "unlabelled result|label it|major".to_string(),
            "echoed task|do not restate|major".to_string(),
        ];
        let (once, changed) = apply_defect_fixes("add two integers", &defects);
        assert!(changed);
        let (twice, changed_again) = apply_defect_fixes(&once, &defects);
        assert!(!changed_again, "{}", twice);
        assert_eq!(once, twice);
    }

    #[test]
    fn second_judge_prompt_demands_one_verdict_line() {
        let text =
            build_second_judge_prompt("add 2 and 3", "the answer is 5", Some("5"), Some("accept"));
        assert!(text.contains("add 2 and 3"));
        assert!(text.contains("the answer is 5"));
        assert!(text.contains("expected result is 5"));
        assert!(text.contains("The verifier judged the worker answer accept"));
        assert!(text.contains("reviewer, not a solver"));
        assert!(text.contains("reply ACCEPT"));
        assert!(text.contains("reply REJECT"));
        assert!(text.contains("exactly one word"));
        let plain = build_second_judge_prompt("add 2 and 3", "5", None, None);
        assert!(!plain.contains("Verifier:"), "{}", plain);
    }

    #[test]
    fn analysis_prompt_can_carry_evidence_draft() {
        let plain = build_analysis_prompt(&brief("analyze", vec![]), "answer");
        let drafted = build_analysis_prompt_with_draft(
            &brief("analyze", vec![]),
            "answer",
            &["NEED|add|from log".to_string()],
        );
        assert!(!plain.contains("Evidence-backed draft"));
        assert!(drafted.contains("Evidence-backed draft"));
        assert!(drafted.contains("NEED|add|from log"));
    }

    #[test]
    fn adapt_budget_shrinks_only_under_pressure() {
        assert_eq!(adapt_budget(100, 1024, 3, 12000), (3, 12000));
        let (turns, chars) = adapt_budget(900, 1024, 3, 12000);
        assert_eq!(turns, 2);
        assert_eq!(chars, 9000);
        let (turns, chars) = adapt_budget(5000, 1024, 1, 2000);
        assert_eq!((turns, chars), (1, 2000));
    }

    #[test]
    fn cap_prompt_trims_only_when_over_budget() {
        let short = cap_prompt("hello", 100);
        assert_eq!(short, ("hello".to_string(), false));
        let long = "a".repeat(500);
        let (capped, trimmed) = cap_prompt(&long, 100);
        assert!(trimmed);
        assert!(capped.chars().count() <= 100 + "...[trimmed]...".len());
        assert!(capped.contains("...[trimmed]..."));
    }

    #[test]
    fn probe_brief_shows_task_inventory_and_protocol() {
        let text = build_prompt(&brief("probe", vec!["add".into()]));
        assert!(text.contains("Task: add two integers"));
        assert!(text.contains("Available harness functions: add"));
        assert!(text.contains("never copy the word 'name'"));
        assert!(text.contains("NEED|add|fn(a: i64, b: i64) -> i64|a + b|add two integers"));
        assert!(text.contains("NEED_NONE"));
        assert!(text.contains("Phase: probe"));
    }

    #[test]
    fn answer_brief_shows_evolved_inventory() {
        let text = build_prompt(&brief("answer", vec!["add".into(), "format_result".into()]));
        assert!(text.contains("add, format_result"));
        assert!(text.contains("Phase: answer"));
        assert!(text.contains("Do not repeat or restate the task"));
        assert!(!text.contains("NEED|name|"));
    }

    #[test]
    fn empty_inventory_is_explicit() {
        assert!(build_prompt(&brief("probe", vec![])).contains("(none yet)"));
    }

    #[test]
    fn blind_brief_hides_the_harness_and_protocol() {
        let text = build_prompt(&brief("blind", vec!["add".into()]));
        assert!(text.contains("Task: add two integers"));
        assert!(!text.contains("harness"));
        assert!(!text.contains("NEED|"));
        assert!(!text.contains("add,"));
    }

    #[test]
    fn continue_prompt_bounds_the_transcript_for_small_contexts() {
        let transcript = vec![
            ("old".into(), "old reply".into()),
            ("new".into(), "new reply".into()),
        ];
        let text = build_continue_prompt("task", &transcript, 1, 40);
        assert!(!text.contains("old reply"));
        assert!(text.contains("new reply"));
        assert!(text.contains("Turn 2"));
    }

    #[test]
    fn replayed_replies_are_truncated_to_the_configured_limit() {
        let long = "x".repeat(200);
        let text = build_continue_prompt("task", &[("u".into(), long)], 1, 40);
        assert!(text.contains("...[trimmed]"));
        let short = build_continue_prompt("task", &[("u".into(), "ok".into())], 1, 40);
        assert!(!short.contains("...[trimmed]"));
    }

    #[test]
    fn answer_prompt_includes_question_and_context() {
        let text = build_answer_prompt(
            "write a report",
            &[("start".into(), "need a value".into())],
            "what value?",
        );
        assert!(text.contains("Question from the working agent: what value?"));
        assert!(text.contains("Turn 1 Agent: need a value"));
        assert!(text.contains("Answer the question directly"));
    }

    #[test]
    fn continue_prompt_keeps_one_task_and_the_transcript() {
        let transcript = vec![("start".into(), "still working".into())];
        let text = build_continue_prompt("write a report", &transcript, 2, 300);
        assert!(text.contains("Task: write a report"));
        assert!(text.contains("Turn 1 Agent: still working"));
        assert!(text.contains("DONE| followed by your own one-line summary"));
        assert!(!text.contains("report written"), "a literal example gets copied verbatim");
        assert!(!text.contains("DONE|<short summary>"), "angle placeholders get copied verbatim");
        let mut b = brief("continue", vec![]);
        b.prompt = text.clone();
        assert_eq!(build_prompt(&b), text);
    }

    #[test]
    fn analysis_prompt_is_passed_through_verbatim() {
        let mut b = brief("analyze", vec![]);
        b.prompt = "judge this answer".into();
        assert_eq!(build_prompt(&b), "judge this answer");
        let analysis = build_analysis_prompt(&b, "the answer is 5");
        assert!(analysis.contains("the answer is 5"));
        assert!(analysis.contains("SCORE|<0-10>"));
    }
}
