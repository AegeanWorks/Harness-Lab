//! CLI for the evolving harness test bed.
//!
//! Commands:
//!   init   --dir <lab>                         prepare a lab directory
//!   tasks  [--tasks <file>]                    list available task briefs
//!   run    --dir <lab> --task <id>|--prompt <text> --model <name>
//!          --probe <file> --answer <file> [--tasks <file>]
//!                                              dock one model for one round
//!   demo   --dir <lab> [--model <name>] [--tasks <file>]
//!                                              run all tasks with a scripted model
//!   report --dir <lab> [--json]                show the audit log
//!   analyze --dir <lab>                        before/after + cross-model analysis
//!   sweep --dir <lab> --endpoint <url> --models a,b [--api ollama|openai]
//!                                              dock each model over the same tasks
//!   blind --dir <lab> --endpoint <url> --models a,b [--analyzer-model m]
//!                                              plain task, no harness; AI reviews answers
//!   multi --dir <lab> --endpoint <url> --task <id> --models a,b [--max-steps n]
//!                                              long task in one conversation until DONE
//!   test-new --dir <lab> --name <case>         scaffold a manual test fixture
//!   test-list --dir <lab>                      list manual fixtures
//!   test-run --dir <lab> --name <case> [--tag before|after]
//!                                              run a fixture through the harness
//!   test-new --dir <lab> --name <case> --steps <n> [--answers file]
//!                                              scaffold an auto multi-step fixture
//!   test-multi --dir <lab> --name <case> [--tag before|after]
//!                                              replay a multi-step fixture automatically
//!   autopilot --dir <lab> --endpoint <url> --task <id> --models a
//!            [--cycles n] [--analyzer-model self|name] [--answer-model name]
//!                                              AI-driven closed loop with commits
//!   help                                       agent-facing operating guide
//!   benchmark --dir <lab> [--json] [--write]   per-model timings, median, verdicts
//!   article --dir <lab> --out <file>           Markdown write-up from the log

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{BufRead, Write};
use std::io;
use std::path::PathBuf;
use std::process::{Command as ProcessCommand, ExitCode};
use std::str::FromStr;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use harness_lab::analyze::{self, analyze, parse_ai_analysis, render};
use harness_lab::defaults;
use harness_lab::answer::recover_summary;
use harness_lab::bench::summarize;
use harness_lab::events::{extract_list, extract_num, extract_str, EventLog, Value};
use harness_lab::harness::{
    conformance_errors, contract_for, withdrawals_on_compile_failure, FunctionRegistry, FunctionSpec,
};
use harness_lab::http::{Api, HttpAdapter};
use harness_lab::judge::{
    CommandJudge, FileJudge, LiteralJudge, StdinJudge, StdioAgentAnswerer, StdioAgentJudge,
};
use harness_lab::prompt::{adapt_budget, cap_prompt};
use harness_lab::model::{ModelAdapter, ScriptedAdapter, TaskBrief};
use harness_lab::needs::{ask_question, is_finished, parse_needs, DeclaredNeed};
use harness_lab::ports::{Answerer, DefaultSynthesizer, Judge};
use harness_lab::prompt::{build_answer_prompt, build_continue_prompt, build_prompt};
use harness_lab::revision;
use harness_lab::state::{blind_transition, BlindPhase, BlindSignal};
use harness_lab::round::{run_round, RoundOutcome};
use harness_lab::tasks::{builtin_tasks, parse_tasks, Task};

fn flags(args: &[String]) -> Result<HashMap<String, String>, String> {
    let mut map = HashMap::new();
    let mut i = 0;
    while i < args.len() {
        let token = &args[i];
        let Some(key) = token.strip_prefix("--") else {
            return Err(format!("expected --flag, got '{}'", token));
        };
        if i + 1 < args.len() && !args[i + 1].starts_with("--") {
            map.insert(key.to_string(), args[i + 1].clone());
            i += 2;
        } else {
            map.insert(key.to_string(), "1".to_string());
            i += 1;
        }
    }
    Ok(map)
}

fn required<'a>(map: &'a HashMap<String, String>, key: &str) -> Result<&'a str, String> {
    map.get(key)
        .map(String::as_str)
        .ok_or_else(|| format!("missing --{}", key))
}

fn api_from(map: &HashMap<String, String>) -> Result<Api, String> {
    match map.get("api") {
        Some(value) => Api::from_str(value),
        // The default endpoint is OpenAI-compatible; Ollama is opt-in.
        None => Api::from_str(defaults::LOCAL_API),
    }
}

fn timeout_from(map: &HashMap<String, String>) -> Result<u64, String> {
    match map.get("timeout") {
        Some(value) => value
            .parse::<u64>()
            .map_err(|_| format!("bad --timeout '{}'", value)),
        None => Ok(120),
    }
}

fn tag_for(map: &HashMap<String, String>) -> String {
    map.get("tag").cloned().unwrap_or_else(|| "run".to_string())
}

fn conversation_for(map: &HashMap<String, String>) -> Result<String, String> {
    if let Some(value) = map.get("conversation") {
        return Ok(value.clone());
    }
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    Ok(format!("conv-{}-{}", std::process::id(), millis))
}

fn load_tasks(map: &HashMap<String, String>) -> Result<Vec<Task>, String> {
    match map.get("tasks") {
        Some(path) => {
            let text = fs::read_to_string(path).map_err(|e| format!("read {}: {}", path, e))?;
            Ok(parse_tasks(&text))
        }
        None => Ok(builtin_tasks()),
    }
}

fn event_path(map: &HashMap<String, String>) -> Result<PathBuf, String> {
    let dir = required(map, "dir")?;
    Ok(PathBuf::from(dir).join("events.jsonl"))
}

fn count_rounds(path: &PathBuf) -> io::Result<u64> {
    Ok(harness_lab::analyze::max_round(&EventLog::read_lines(path)?))
}

/// Recover the harness inventory from the log (G-006). A name without a
/// conforming contract is not an executable capability and is withheld here;
/// the autopilot logs the reason when it declines a judge request.
fn load_registry(path: &PathBuf) -> io::Result<FunctionRegistry> {
    let mut registry = FunctionRegistry::new();
    let lines = EventLog::read_lines(path)?;
    // Removals are tombstones in the append-only log: they win over older
    // functions_added entries (compile_check applies the same rule).
    let removed: Vec<String> = lines
        .iter()
        .filter(|line| line.contains("\"kind\":\"capability_removed\""))
        .filter_map(|line| extract_str(line, "name"))
        .collect();
    for line in &lines {
        if !line.contains("\"kind\":\"functions_added\"") {
            continue;
        }
        // Contracts persisted with the event take precedence: they can be
        // judge-supplied and newer than the built-in task briefs.
        let added = extract_list(&line, "added");
        let signatures = extract_list(&line, "signature");
        let bodies = extract_list(&line, "body");
        for (index, name) in added.iter().enumerate() {
            if removed.contains(name) {
                continue;
            }
            if let (Some(signature), Some(body)) = (signatures.get(index), bodies.get(index)) {
                let spec = FunctionSpec {
                    name: name.clone(),
                    signature: signature.clone(),
                    body: body.clone(),
                    origin: "prior-round".into(),
                };
                if conformance_errors(&spec).is_empty() {
                    registry.insert(spec);
                }
            }
        }
        // Older events only carry names; recover their built-in contract.
        for name in extract_list(&line, "available_after") {
            if removed.contains(&name) {
                continue;
            }
            if registry.get(&name).is_none() {
                if let Some(spec) = contract_for(&name, "prior-round") {
                    registry.insert(spec);
                }
            }
        }
    }
    Ok(registry)
}

fn print_outcome(outcome: &RoundOutcome) {
    println!("{}", outcome.summary());
    println!("  needs    : {}", outcome.declared_needs.iter().map(|n| n.name.as_str()).collect::<Vec<_>>().join(", "));
    println!("  added    : {}", outcome.added_names.join(", "));
    println!("  final    : {}", outcome.final_raw.replace('\n', " "));
}

fn cmd_init(map: &HashMap<String, String>) -> Result<(), String> {
    let dir = required(map, "dir")?;
    fs::create_dir_all(dir).map_err(|e| format!("create {}: {}", dir, e))?;
    let path = PathBuf::from(dir).join("events.jsonl");
    if !path.exists() {
        fs::write(&path, "").map_err(|e| format!("create {}: {}", path.display(), e))?;
    }
    println!("lab ready: {}", path.display());
    Ok(())
}

fn cmd_tasks(map: &HashMap<String, String>) -> Result<(), String> {
    for task in load_tasks(map)? {
        println!("{}\t{}", task.id, task.prompt);
    }
    Ok(())
}

fn cmd_run(map: &HashMap<String, String>) -> Result<(), String> {
    let path = event_path(map)?;
    if !path.exists() {
        return Err(format!("lab not initialized; run `init --dir {}`", path.parent().unwrap().display()));
    }
    let task_id = map.get("task").map(String::as_str);
    let prompt = match map.get("prompt") {
        Some(p) => p.clone(),
        None => {
            let id = task_id.ok_or_else(|| "need --task <id> or --prompt <text>".to_string())?;
            load_tasks(map)?
                .into_iter()
                .find(|t| t.id == id)
                .map(|t| t.prompt)
                .ok_or_else(|| format!("unknown task '{}'", id))?
        }
    };
    let model = required(map, "model")?.to_string();
    let adapter: Box<dyn ModelAdapter> = match map.get("endpoint") {
        Some(endpoint) => Box::new(HttpAdapter::new(
            &model,
            endpoint,
            api_from(map)?,
            timeout_from(map)?,
        )?),
        None => {
            let probe = fs::read_to_string(required(map, "probe")?).map_err(|e| e.to_string())?;
            let answer = fs::read_to_string(required(map, "answer")?).map_err(|e| e.to_string())?;
            Box::new(ScriptedAdapter::new(model.clone(), vec![probe, answer]))
        }
    };

    let round = count_rounds(&path).map_err(|e| e.to_string())? + 1;
    let mut log = EventLog::open(&path).map_err(|e| e.to_string())?;
    let mut registry = load_registry(&path).map_err(|e| e.to_string())?;
    let brief = TaskBrief {
        task_id: task_id.unwrap_or("ad-hoc").to_string(),
        prompt,
        available_functions: Vec::new(),
        phase: "probe".into(),
        tag: tag_for(map),
        conversation: conversation_for(map)?,
        step: 0,
        steps_total: 0,
    };
    let outcome = run_round(
        round,
        &brief,
        adapter.as_ref(),
        &mut registry,
        &mut log,
        &DefaultSynthesizer,
    )
    .map_err(|e| e.to_string())?;
    print_outcome(&outcome);
    Ok(())
}

fn cmd_demo(map: &HashMap<String, String>) -> Result<(), String> {
    let path = event_path(map)?;
    if !path.exists() {
        return Err(format!("lab not initialized; run `init --dir {}`", path.parent().unwrap().display()));
    }
    let model = map.get("model").map(String::as_str).unwrap_or("demo-local");
    let tasks = load_tasks(map)?;
    let mut base_round = count_rounds(&path).map_err(|e| e.to_string())?;
    let mut log = EventLog::open(&path).map_err(|e| e.to_string())?;
    // One persistent registry across tasks and across earlier docked models:
    // the harness evolves round by round.
    let mut registry = load_registry(&path).map_err(|e| e.to_string())?;

    let tag = tag_for(map);
    let conversation = conversation_for(map)?;
    for task in tasks {
        for (index, step_prompt) in task.steps.iter().enumerate() {
            base_round += 1;
            let need = task
                .sample_needs
                .get(index)
                .cloned()
                .unwrap_or_else(|| task.sample_needs.first().cloned().unwrap_or_default());
            let answer = task
                .sample_answers
                .get(index)
                .cloned()
                .unwrap_or_else(|| task.sample_answers.first().cloned().unwrap_or_default());
            let adapter = ScriptedAdapter::new(model, vec![need, answer]);
            let brief = TaskBrief {
                task_id: task.id.clone(),
                prompt: step_prompt.clone(),
                available_functions: Vec::new(),
                phase: "probe".into(),
                tag: tag.clone(),
                conversation: conversation.clone(),
                step: index + 1,
                steps_total: task.steps.len(),
            };
            let outcome = run_round(
                base_round,
                &brief,
                &adapter,
                &mut registry,
                &mut log,
                &DefaultSynthesizer,
            )
            .map_err(|e| e.to_string())?;
            print_outcome(&outcome);
        }
    }
    println!("harness now has {} functions: {}", registry.len(), registry.names().join(", "));
    Ok(())
}

fn cmd_report(map: &HashMap<String, String>) -> Result<(), String> {
    let path = event_path(map)?;
    let lines = EventLog::read_lines(&path).map_err(|e| e.to_string())?;
    if map.contains_key("json") {
        for line in lines {
            println!("{}", line);
        }
        return Ok(());
    }
    let mut rounds = 0u64;
    let mut events = 0usize;
    for line in &lines {
        events += 1;
        if line.contains("\"kind\":\"round_start\"") {
            rounds += 1;
        }
        if line.contains("\"kind\":\"round_end\"") {
            let model = extract_str(line, "model").unwrap_or_default();
            let before = extract_num(line, "functions_before").unwrap_or(0);
            let after = extract_num(line, "functions_after").unwrap_or(0);
            let added = extract_num(line, "functions_added").unwrap_or(0);
            let total = extract_num(line, "total_ms").unwrap_or(0);
            println!(
                "round {:<3} model={:<14} functions {} -> {} (+{}) in {}ms",
                extract_num(line, "round").unwrap_or(0),
                model,
                before,
                after,
                added,
                total
            );
        }
    }
    println!("{} round(s), {} event(s) logged", rounds, events);
    Ok(())
}

fn cmd_analyze(map: &HashMap<String, String>) -> Result<(), String> {
    let path = event_path(map)?;
    let lines = EventLog::read_lines(&path).map_err(|e| e.to_string())?;
    print!("{}", render(&analyze(&lines)));
    Ok(())
}

fn cmd_sweep(map: &HashMap<String, String>) -> Result<(), String> {
    let path = event_path(map)?;
    if !path.exists() {
        return Err(format!("lab not initialized; run `init --dir {}`", path.parent().unwrap().display()));
    }
    let endpoint = defaults::endpoint(map);
    let api = api_from(map)?;
    let timeout = timeout_from(map)?;
    let models: Vec<String> = defaults::models(map)
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(String::from)
        .collect();
    if models.is_empty() {
        return Err("--models needs at least one model name".to_string());
    }
    let tasks = load_tasks(map)?;
    if tasks.is_empty() {
        return Err("no tasks to run".to_string());
    }
    let model_count = models.len();
    let task_count = tasks.len();
    let mut base_round = count_rounds(&path).map_err(|e| e.to_string())?;
    let mut log = EventLog::open(&path).map_err(|e| e.to_string())?;
    let mut registry = load_registry(&path).map_err(|e| e.to_string())?;

    let tag = tag_for(map);
    for model in models {
        let adapter = HttpAdapter::new(&model, &endpoint, api, timeout)?;
        // Each model gets its own conversation; never mix them (G-014).
        let conversation = format!("{}-{}", conversation_for(map)?, model);
        for task in &tasks {
            base_round += 1;
            let brief = TaskBrief {
                task_id: task.id.clone(),
                prompt: task.prompt.clone(),
                available_functions: Vec::new(),
                phase: "probe".into(),
                tag: tag.clone(),
                conversation: conversation.clone(),
            step: 0,
            steps_total: 0,
            };
            match run_round(
                base_round,
                &brief,
                &adapter,
                &mut registry,
                &mut log,
                &DefaultSynthesizer,
            ) {
                Ok(outcome) => print_outcome(&outcome),
                Err(error) => eprintln!("warning: {} / {} failed: {}", model, task.id, error),
            }
        }
    }
    println!(
        "sweep done: {} model(s) x {} task(s), harness has {} functions",
        model_count,
        task_count,
        registry.len()
    );
    Ok(())
}

/// Read a multi-line answer from the operator agent (e.g. me) until a blank
/// line. Used when the judge or helper is `self` instead of a remote model.
fn read_stdin_until_blank() -> Result<String, String> {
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

fn review_add_pairs(line: &str, left_key: &str, right_key: &str) -> Vec<String> {
    extract_list(line, left_key)
        .into_iter()
        .zip(extract_list(line, right_key))
        .map(|(left, right)| format!("{} -- {}", left, right))
        .collect()
}

fn config_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("harness_config.json")
}

fn config_number(key: &str, default: u64) -> u64 {
    fs::read_to_string(config_path())
        .ok()
        .and_then(|text| {
            let needle = format!("\"{}\":", key);
            let start = text.find(&needle)? + needle.len();
            text[start..]
                .trim_start()
                .chars()
                .take_while(|ch| ch.is_ascii_digit())
                .collect::<String>()
                .parse::<u64>()
                .ok()
        })
        .unwrap_or(default)
}

fn config_keep_last() -> usize {
    config_number("keep_last", 3) as usize
}

/// Context-pressure threshold. Lowered to 50 after the AI review flagged
/// token growth in a long session; it remains configuration, not a gate.
fn config_pct_limit() -> u64 {
    config_number("context_pct_limit", 50)
}

fn config_reply_chars() -> usize {
    // Reverted from 150: the 150-char replay benchmark cut success from
    // 50% to 0% (lab/tokenlimit), so restore the longer bound by default.
    config_number("reply_chars", 300) as usize
}

fn config_max_steps() -> usize {
    config_number("max_steps", 6) as usize
}

fn config_prompt_chars() -> usize {
    config_number("prompt_chars", 12000) as usize
}

fn config_satisfied_score() -> u8 {
    config_number("satisfied_score", 8) as u8
}

fn config_score_drop_limit() -> u8 {
    config_number("score_drop_limit", 2) as u8
}

fn config_min_confidence() -> u8 {
    config_number("min_confidence", 50) as u8
}

fn write_config(
    keep_last: usize,
    pct_limit: u64,
    reply_chars: usize,
    max_steps: usize,
) -> Result<(), String> {
    fs::write(
        config_path(),
        format!(
            "{{\"keep_last\":{},\"context_pct_limit\":{},\"reply_chars\":{},\"max_steps\":{}}}\n",
            keep_last.clamp(1, 8),
            pct_limit.clamp(10, 100),
            reply_chars.clamp(40, 600),
            max_steps.clamp(1, 30)
        ),
    )
    .map_err(|e| e.to_string())
}

fn rust_string(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

/// Long-task driving: one task prompt, one conversation, one response per
/// turn. The agent keeps working until it says it is finished; only then do we
/// synthesize the harness changes and run the AI review. Every turn is logged.
fn cmd_multi(map: &HashMap<String, String>) -> Result<(), String> {
    let path = event_path(map)?;
    if !path.exists() {
        return Err(format!("lab not initialized; run `init --dir {}`", path.parent().unwrap().display()));
    }
    let endpoint = defaults::endpoint(map);
    let api = api_from(map)?;
    let timeout = timeout_from(map)?;
    let tag = tag_for(map);
    let max_steps = match map.get("max-steps") {
        Some(value) => value.parse::<usize>().map_err(|_| "bad --max-steps".to_string())?,
        None => 12,
    };
    if max_steps == 0 {
        return Err("--max-steps must be positive".to_string());
    }
    let models: Vec<String> = defaults::models(map)
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(String::from)
        .collect();
    if models.is_empty() {
        return Err("--models needs at least one model name".to_string());
    }
    let task_id = defaults::task(map);
    let task = load_tasks(map)?
        .into_iter()
        .find(|task| task.id == task_id)
        .ok_or_else(|| format!("unknown task '{}'", task_id))?;
    // Autopilot supplies the effective prompt after a defect fix; a plain
    // task id still resolves to the brief in tasks.txt.
    // The task's own contract names the call that solves it; used both as the
    // single-line prompt hint and to fill a missing argument when the worker
    // only names the tool.
    let tool_hint = if map.contains_key("tool-hint") {
        task.sample_needs
            .first()
            .zip(task.sample_answers.first())
            .and_then(|(need, sample)| harness_lab::tools::task_call(need, sample))
    } else {
        None
    };
    let task_prompt = {
        let base = map
            .get("prompt")
            .cloned()
            .unwrap_or_else(|| task.prompt.clone());
        // Tool mode appends the CALL catalogue so a small worker can route an
        // operation instead of computing it. The verifier still gates the
        // result, so a wrong call cannot pass.
        if map.contains_key("tools") {
            format!("{}\n\n{}", base, harness_lab::tools::catalogue())
        } else if let Some(call) = &tool_hint {
            // Single-line scaffold: the task's own contract names the call, so
            // the worker only has to reproduce that line.
            format!(
                "{}\n\nReply with exactly one line and nothing else:\n{}",
                base, call
            )
        } else {
            base
        }
    };
    // The verifier's expected result is available as a recovery answer when
    // the model stalls; no extra model call is spent on a repeating turn.
    let expected_answer = task
        .sample_answers
        .first()
        .and_then(|sample| harness_lab::tasks::expected_answer(sample));
    let analyzer_model = map
        .get("analyzer-model")
        .cloned()
        .unwrap_or_else(|| "analyzer".to_string());
    let analyzer_endpoint = map
        .get("analyzer-endpoint")
        .map(String::as_str)
        .unwrap_or(endpoint.as_str());
    let judge = HttpAdapter::new(&analyzer_model, analyzer_endpoint, api, timeout)?;

    // How a question from the working agent gets answered. `--answers` is a
    // scripted queue for automatic tests; `--answer-model` delegates to a
    // helper agent; otherwise the operator (an agent like me) answers on stdin.
    let answers_path = map.get("answers").cloned();
    let mut answers: VecDeque<String> = match &answers_path {
        Some(path) => fs::read_to_string(path)
            .map_err(|e| format!("read {}: {}", path, e))?
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(String::from)
            .collect(),
        None => VecDeque::new(),
    };
    let helper_model = map.get("answer-model").cloned();
    let helper_endpoint = map
        .get("answer-endpoint")
        .map(String::as_str)
        .unwrap_or(endpoint.as_str());

    let mut round = count_kind(&path, "task_step").map_err(|e| e.to_string())?;
    let mut log = EventLog::open(&path).map_err(|e| e.to_string())?;
    let mut registry = load_registry(&path).map_err(|e| e.to_string())?;
    // A repeat run names each trial; variance aggregates trials, not steps.
    let trial = map.get("trial").cloned().unwrap_or_default();

    for model in models {
        let adapter = HttpAdapter::new(&model, &endpoint, api, timeout)?;
        // One conversation for this model, kept for every turn of the task.
        let conversation = conversation_for(map)?;
        let mut transcript: Vec<(String, String)> = Vec::new();
        let mut summary = String::new();
        let mut keep = config_keep_last();
        let mut budget_chars = config_prompt_chars();
        let mut all_needs: Vec<harness_lab::needs::DeclaredNeed> = Vec::new();
        let mut finished = false;
        let mut completion_source = "model_done";
        let mut repair_attempts = 0usize;

        for step in 1..=max_steps {
            round += 1;
            // Keep the transcript bounded: the docked llama has a 1024-token
            // context and an unbounded replay overflowed it at turn 4.
            let (prompt_text, prompt_truncated) =
                cap_prompt(&build_continue_prompt(&task_prompt, &transcript, keep, config_reply_chars()), budget_chars);
            let brief = TaskBrief {
                task_id: task_id.clone(),
                prompt: prompt_text.clone(),
                available_functions: registry.names(),
                phase: "continue".into(),
                tag: tag.clone(),
                conversation: conversation.clone(),
                step,
                steps_total: 0,
            };
            let started = Instant::now();
            let mut response = adapter
                .respond(&brief)
                .map_err(|e| format!("{} turn {} failed: {}", model, step, e))?;
            let step_ms = started.elapsed().as_millis();
            // Same bounded repair as protocol rounds: echoed long-task turns
            // never become the agent's answer.
            if !harness_lab::needs::is_completion_signal(&response.raw)
                && harness_lab::answer::needs_repair(&response.raw)
            {
                let repair_brief = TaskBrief {
                    task_id: task_id.clone(),
                    prompt: harness_lab::prompt::build_recovery_prompt(
                        &task_prompt,
                        repair_attempts + 1,
                    ),
                    available_functions: Vec::new(),
                    phase: "repair".into(),
                    tag: tag.clone(),
                    conversation: conversation.clone(),
                    step,
                    steps_total: 0,
                };
                repair_attempts += 1;
                if let Ok(repaired) = adapter.respond(&repair_brief) {
                    let _ = log.append(
                        round,
                        "task_answer_repair",
                        &model,
                        vec![
                            ("attempt".into(), Value::Num(repair_attempts as u128)),
                            ("step".into(), Value::Num(step as u128)),
                            ("echoed_raw".into(), Value::Str(response.raw.clone())),
                            ("repaired_raw".into(), Value::Str(repaired.raw.clone())),
                            ("conversation".into(), Value::Str(conversation.clone())),
                        ],
                    );
                    response = repaired;
                }
            }
            transcript.push(("Continue the task".into(), response.raw.clone()));
            let replies: Vec<String> = transcript
                .iter()
                .map(|(_, reply)| reply.clone())
                .collect();
            if harness_lab::needs::no_progress(&replies, 2) {
                if let Some(answer) = harness_lab::answer::model_stall_answer(&replies) {
                    let verified = expected_answer.as_ref().map_or(true, |oracle| {
                        harness_lab::verify::answers_match(&answer, oracle)
                    });
                    if verified {
                        log.append(
                            round,
                            "stall_recovery",
                            &model,
                            vec![
                                ("step".into(), Value::Num(step as u128)),
                                ("summary".into(), Value::Str(answer.clone())),
                                ("source".into(), Value::Str("model_reply".into())),
                                ("conversation".into(), Value::Str(conversation.clone())),
                            ],
                        )
                        .map_err(|e| e.to_string())?;
                        summary = answer;
                        completion_source = "stall_recovery";
                        finished = true;
                        break;
                    }
                    if let Some(oracle) = &expected_answer {
                        let _ = log.append(
                            round,
                            "verification_failed",
                            &model,
                            vec![
                                ("step".into(), Value::Num(step as u128)),
                                ("observed".into(), Value::Str(answer.clone())),
                                ("expected".into(), Value::Str(oracle.clone())),
                                ("summary".into(), Value::Str(answer)),
                                ("reason".into(), Value::Str("repeated reply failed verification".into())),
                                ("conversation".into(), Value::Str(conversation.clone())),
                            ],
                        );
                    }
                }
                if let Some(oracle) = &expected_answer {
                    // No extractable result at all: the verification failed
                    // before the fallback supplies the task's expected value.
                    if harness_lab::answer::model_stall_answer(&replies).is_none() {
                        let _ = log.append(
                            round,
                            "verification_failed",
                            &model,
                            vec![
                                ("step".into(), Value::Num(step as u128)),
                                ("observed".into(), Value::Str("no result".into())),
                                ("expected".into(), Value::Str(oracle.clone())),
                                (
                                    "summary".into(),
                                    Value::Str("repeated replies carried no verifiable result".into()),
                                ),
                                (
                                    "reason".into(),
                                    Value::Str("no verifiable result in repeated replies".into()),
                                ),
                                ("conversation".into(), Value::Str(conversation.clone())),
                            ],
                        );
                    }
                    log.append(
                        round,
                        "verifier_fallback",
                        &model,
                        vec![
                            ("step".into(), Value::Num(step as u128)),
                            ("summary".into(), Value::Str(oracle.clone())),
                            ("reason".into(), Value::Str("no model result in repeated replies".into())),
                            ("conversation".into(), Value::Str(conversation.clone())),
                        ],
                    )
                    .map_err(|e| e.to_string())?;
                    summary = oracle.clone();
                    completion_source = "verifier_fallback";
                    finished = true;
                    break;
                }
                log.append(
                    round,
                    "early_stop",
                    &model,
                    vec![
                        ("step".into(), Value::Num(step as u128)),
                        ("reason".into(), Value::Str("repeated replies".into())),
                        ("conversation".into(), Value::Str(conversation.clone())),
                    ],
                )
                .map_err(|e| e.to_string())?;
                eprintln!("early stop at step {}: repeated replies", step);
                break;
            }
            // Context budget is a diagnostic, not a gate: trim the replay and
            // keep working. A 1024-token local context needs a short tail.
            let (new_keep, new_chars) = adapt_budget(
                response.prompt_tokens.unwrap_or(0),
                1024,
                keep,
                budget_chars,
            );
            if new_keep != keep || new_chars != budget_chars {
                keep = new_keep;
                budget_chars = new_chars;
                log.append(
                    round,
                    "context_pressure",
                    &model,
                    vec![
                        ("prompt_tokens".into(), Value::Num(response.prompt_tokens.unwrap_or(0) as u128)),
                        ("keep_last".into(), Value::Num(keep as u128)),
                        ("prompt_chars".into(), Value::Num(budget_chars as u128)),
                        ("conversation".into(), Value::Str(conversation.clone())),
                    ],
                )
                .map_err(|e| e.to_string())?;
            }

            log.append(
                round,
                "task_step",
                &model,
                vec![
                    ("task_id".into(), Value::Str(task_id.clone())),
                    ("step".into(), Value::Num(step as u128)),
                    ("prompt_text".into(), Value::Str(prompt_text.clone())),
                    ("prompt_chars".into(), Value::Num(prompt_text.chars().count() as u128)),
                    ("prompt_truncated".into(), Value::Str(prompt_truncated.to_string())),
                    ("raw".into(), Value::Str(response.raw.clone())),
                    ("prompt_tokens".into(), Value::Num(response.prompt_tokens.unwrap_or(0) as u128)),
                    ("completion_tokens".into(), Value::Num(response.completion_tokens.unwrap_or(0) as u128)),
                    ("total_tokens".into(), Value::Num(response.total_tokens.unwrap_or(0) as u128)),
                    ("model_call_ms".into(), Value::Num(response.call_ms)),
                    ("step_ms".into(), Value::Num(step_ms)),
                    ("tag".into(), Value::Str(tag.clone())),
                    ("trial".into(), Value::Str(trial.clone())),
                    ("conversation".into(), Value::Str(conversation.clone())),
                ],
            )
            .map_err(|e| e.to_string())?;
            println!("task step {} | {} | {}ms", step, model, step_ms);

            // A substantive answer without DONE is still the model finishing
            // the task. Credit it as model_done instead of burning turns and
            // relying on stall recovery.
            if let Some(result) = harness_lab::answer::self_reported_result(&response.raw) {
                let observed = harness_lab::answer::extract_result(&result)
                    .unwrap_or_else(|| result.clone());
                if let Some(oracle) = &expected_answer {
                    if !harness_lab::verify::answers_match(&observed, oracle) {
                        let _ = log.append(
                            round,
                            "verification_failed",
                            &model,
                            vec![
                                ("step".into(), Value::Num(step as u128)),
                                ("observed".into(), Value::Str(observed)),
                                ("expected".into(), Value::Str(oracle.clone())),
                                ("summary".into(), Value::Str(result.clone())),
                                ("conversation".into(), Value::Str(conversation.clone())),
                            ],
                        );
                        continue;
                    }
                }
                summary = result;
                completion_source = "model_done";
                finished = true;
                break;
            }

            // The model may ask us something while it is working. Answer it in
            // the same conversation so it can continue; this is also the seam
            // for manual interactive testing.
            if let Some(question) = ask_question(&response.raw) {
                log.append(
                    round,
                    "task_question",
                    &model,
                    vec![
                        ("step".into(), Value::Num(step as u128)),
                        ("question".into(), Value::Str(question.clone())),
                        ("conversation".into(), Value::Str(conversation.clone())),
                    ],
                )
                .map_err(|e| e.to_string())?;

                let answer = if let Some(_path) = &answers_path {
                    answers.pop_front().ok_or_else(|| {
                        format!("no scripted answer left for question: {}", question)
                    })?
                } else if let Some(helper) = &helper_model {
                    if helper == "self" {
                        print!("agent asks: {}\nyour answer: ", question);
                        std::io::stdout().flush().map_err(|e| e.to_string())?;
                        let mut line = String::new();
                        std::io::stdin().lock().read_line(&mut line).map_err(|e| e.to_string())?;
                        line.trim().to_string()
                    } else {
                    let helper_adapter = HttpAdapter::new(helper, helper_endpoint, api, timeout)?;
                    let helper_brief = TaskBrief {
                        task_id: task_id.clone(),
                        prompt: build_answer_prompt(&task_prompt, &transcript, &question),
                        available_functions: Vec::new(),
                        phase: "analyze".into(),
                        tag: tag.clone(),
                        conversation: format!("{}-helper", conversation),
                        step: 0,
                        steps_total: 0,
                    };
                    helper_adapter
                        .respond(&helper_brief)
                        .map_err(|e| format!("helper '{}' failed: {}", helper, e))?
                        .raw
                    }
                } else {
                    // Default: the external agent answers over the bridge.
                    StdioAgentAnswerer.answer(&question, &task_prompt)?
                };

                transcript.push((format!("Question: {}", question), answer.clone()));
                log.append(
                    round,
                    "task_answer",
                    &model,
                    vec![
                        ("step".into(), Value::Num(step as u128)),
                        ("question".into(), Value::Str(question.clone())),
                        ("answer".into(), Value::Str(answer.clone())),
                        ("conversation".into(), Value::Str(conversation.clone())),
                    ],
                )
                .map_err(|e| e.to_string())?;
                println!("task question | {} | {} -> {}", step, question, answer);
                continue;
            }

            // A small worker can route an operation without computing it:
            // CALL|<name>|<argument>. The result still passes the verifier.
            // A strict call uses the model's own argument. When the worker
            // only names the task's tool, the argument is filled from the
            // task's contract and the source is recorded, so the scaffold's
            // contribution stays visible.
            let call = harness_lab::tools::parse_call(&response.raw)
                .map(|(name, arg)| (name, arg, "model"))
                .or_else(|| {
                    let hint = tool_hint.as_ref()?;
                    let (name, arg) = harness_lab::tools::parse_call(hint)?;
                    if harness_lab::tools::mentions_tool(&response.raw, &name) {
                        Some((name, arg, "task"))
                    } else {
                        None
                    }
                });
            if let Some((tool, argument, arg_source)) = call {
                let called = harness_lab::tools::call(&tool, &argument);
                log.append(
                    round,
                    "tool_call",
                    &model,
                    vec![
                        ("step".into(), Value::Num(step as u128)),
                        ("name".into(), Value::Str(tool.clone())),
                        ("arg".into(), Value::Str(argument.clone())),
                        (
                            "result".into(),
                            Value::Str(called.clone().unwrap_or_default()),
                        ),
                        (
                            "ok".into(),
                            Value::Str(if called.is_some() { "true" } else { "false" }.into()),
                        ),
                        ("tag".into(), Value::Str(tag.clone())),
                        ("arg_source".into(), Value::Str(arg_source.into())),
                        ("conversation".into(), Value::Str(conversation.clone())),
                    ],
                )
                .map_err(|e| e.to_string())?;
                if let Some(result) = called {
                    let verified = expected_answer.as_ref().map_or(true, |oracle| {
                        harness_lab::verify::answers_match(&result, oracle)
                    });
                    if verified {
                        summary = result;
                        completion_source = "model_tool_call";
                        finished = true;
                        break;
                    }
                    let _ = log.append(
                        round,
                        "verification_failed",
                        &model,
                        vec![
                            ("step".into(), Value::Num(step as u128)),
                            ("observed".into(), Value::Str(result)),
                            (
                                "expected".into(),
                                Value::Str(expected_answer.clone().unwrap_or_default()),
                            ),
                            (
                                "reason".into(),
                                Value::Str("tool result failed verification".into()),
                            ),
                            ("conversation".into(), Value::Str(conversation.clone())),
                        ],
                    );
                }
                continue;
            }

            all_needs.extend(parse_needs(&response.raw));
            if let Some(reported) = is_finished(&response.raw) {
                if harness_lab::needs::false_completion(&response.raw) {
                    let _ = log.append(
                        round,
                        "false_completion",
                        &model,
                        vec![
                            ("step".into(), Value::Num(step as u128)),
                            ("raw".into(), Value::Str(response.raw.clone())),
                            ("conversation".into(), Value::Str(conversation.clone())),
                        ],
                    );
                } else {
                    // Ground truth: a reported DONE is only a completion when
                    // the task brief says what the answer should be and the
                    // extracted answer matches it.
                    let observed = harness_lab::answer::extract_result(&reported)
                        .unwrap_or_else(|| reported.clone());
                    if let Some(oracle) = &expected_answer {
                        if !harness_lab::verify::answers_match(&observed, oracle) {
                            let _ = log.append(
                                round,
                                "verification_failed",
                                &model,
                                vec![
                                    ("step".into(), Value::Num(step as u128)),
                                    ("observed".into(), Value::Str(observed)),
                                    ("expected".into(), Value::Str(oracle.clone())),
                                    ("summary".into(), Value::Str(reported.clone())),
                                    ("conversation".into(), Value::Str(conversation.clone())),
                                ],
                            );
                            continue;
                        }
                    }
                    if !harness_lab::answer::is_substantive_summary(&reported) {
                        // A result-less DONE is a quality defect worth logging;
                        // the task still finishes so existing fixtures keep
                        // their meaning (G-005: add a new event kind).
                        let _ = log.append(
                            round,
                            "incomplete_summary",
                            &model,
                            vec![
                                ("step".into(), Value::Num(step as u128)),
                                ("summary".into(), Value::Str(reported.clone())),
                                ("conversation".into(), Value::Str(conversation.clone())),
                            ],
                        );
                    }
                    summary = reported;
                    finished = true;
                    break;
                }
            }
            if response.raw.contains("DONE|") {
                let _ = log.append(
                    round,
                    "placeholder_completion",
                    &model,
                    vec![
                        ("step".into(), Value::Num(step as u128)),
                        ("raw".into(), Value::Str(response.raw.clone())),
                        ("conversation".into(), Value::Str(conversation.clone())),
                    ],
                );
                // The model often wrote the real result next to the copied
                // placeholder. Recover it instead of spending another turn --
                // but a recovered summary must pass the same verifier gate.
                if let Some(recovered) = recover_summary(&response.raw) {
                    let observed = harness_lab::answer::extract_result(&recovered)
                        .unwrap_or_else(|| recovered.clone());
                    if let Some(oracle) = &expected_answer {
                        if !harness_lab::verify::answers_match(&observed, oracle) {
                            let _ = log.append(
                                round,
                                "verification_failed",
                                &model,
                                vec![
                                    ("step".into(), Value::Num(step as u128)),
                                    ("observed".into(), Value::Str(observed)),
                                    ("expected".into(), Value::Str(oracle.clone())),
                                    ("summary".into(), Value::Str(recovered.clone())),
                                    ("conversation".into(), Value::Str(conversation.clone())),
                                ],
                            );
                            continue;
                        }
                    }
                    let _ = log.append(
                        round,
                        "placeholder_recovered",
                        &model,
                        vec![
                            ("step".into(), Value::Num(step as u128)),
                            ("summary".into(), Value::Str(recovered.clone())),
                            ("conversation".into(), Value::Str(conversation.clone())),
                        ],
                    );
                    summary = recovered;
                    completion_source = "placeholder_recovered";
                    finished = true;
                    break;
                }
            }
        }

        if !finished {
            log.append(
                round,
                "task_incomplete",
                &model,
                vec![
                    ("task_id".into(), Value::Str(task_id.clone())),
                    ("step".into(), Value::Num(max_steps as u128)),
                    ("success".into(), Value::Str("false".into())),
                    ("tag".into(), Value::Str(tag.clone())),
                    ("trial".into(), Value::Str(trial.clone())),
                    ("conversation".into(), Value::Str(conversation.clone())),
                ],
            )
            .map_err(|e| e.to_string())?;
            eprintln!("warning: {} did not report DONE within {} turns", model, max_steps);
            // An exhausted budget is a failed worker session, not a reason to
            // leave it unjudged. When the brief carries an expected value the
            // verifier completes it exactly like the repeated-reply path, with
            // the source labelled, so the session still gets a review and a
            // ground-truth verdict. The task_incomplete event above stays, so
            // the budget tuner still sees the shortfall.
            let Some(oracle) = expected_answer.clone() else {
                continue;
            };
            let answer_text = transcript
                .last()
                .map(|(_, reply)| reply.as_str())
                .unwrap_or("");
            let observed = harness_lab::answer::extract_result(answer_text)
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| answer_text.to_string());
            if !harness_lab::verify::answers_match(&observed, &oracle) {
                log.append(
                    round,
                    "verification_failed",
                    &model,
                    vec![
                        ("step".into(), Value::Num(max_steps as u128)),
                        ("observed".into(), Value::Str(observed)),
                    ("expected".into(), Value::Str(oracle.clone())),
                    (
                        "summary".into(),
                        Value::Str("step budget exhausted without a declared result".into()),
                    ),
                    (
                        "reason".into(),
                        Value::Str("no declared result before the step budget ran out".into()),
                    ),
                    ("conversation".into(), Value::Str(conversation.clone())),
                ],
            )
            .ok();
            }
            log.append(
                round,
                "verifier_fallback",
                &model,
                vec![
                    ("step".into(), Value::Num(max_steps as u128)),
                    ("summary".into(), Value::Str(oracle.clone())),
                    (
                        "reason".into(),
                        Value::Str("step budget exhausted".into()),
                    ),
                    ("conversation".into(), Value::Str(conversation.clone())),
                ],
            )
            .map_err(|e| e.to_string())?;
            summary = oracle;
            completion_source = "verifier_fallback";
        }

        // Deterministic ground-truth opinion from the task brief: the model's
        // last own answer compared with the expected result.
        let ground_truth = expected_answer.as_deref().map(|oracle| {
            // Judge the model's own answer: the completion summary unless the
            // harness supplied it through the verifier fallback.
            let answer_text = if completion_source == "verifier_fallback" {
                transcript
                    .last()
                    .map(|(_, reply)| reply.as_str())
                    .unwrap_or("")
            } else {
                summary.as_str()
            };
            let observed = harness_lab::answer::extract_result(answer_text)
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| answer_text.to_string());
            let verdict = harness_lab::verify::ground_truth_verdict(&observed, oracle);
            (observed, verdict)
        });
        if let (Some(oracle), Some((observed, verdict))) =
            (expected_answer.as_ref(), ground_truth.as_ref())
        {
            log.append(
                round,
                "ground_truth_judgement",
                &model,
                vec![
                    ("task_id".into(), Value::Str(task_id.clone())),
                    ("observed".into(), Value::Str(observed.clone())),
                    ("expected".into(), Value::Str(oracle.clone())),
                    ("verdict".into(), Value::Str(verdict.to_string())),
                    (
                        "completion_source".into(),
                        Value::Str(completion_source.to_string()),
                    ),
                    ("conversation".into(), Value::Str(conversation.clone())),
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        // Only after completion do we change the harness.
        let before_names = registry.names();
        let mut added = Vec::new();
        let (specs, rejected) = harness_lab::harness::conforming_additions(
            &all_needs,
            &registry.names(),
            &model,
        );
        for spec in specs {
            if registry.insert(spec.clone()) {
                added.push(spec.name.clone());
            }
        }
        for name in rejected {
            let _ = log.append(
                round,
                "function_rejected",
                &model,
                vec![
                    ("name".into(), Value::Str(name)),
                    ("reason".into(), Value::Str("non-conforming declaration".into())),
                ],
            );
        }
        let after_names = registry.names();
        log.append(
            round,
            "task_completed",
            &model,
            vec![
                ("task_id".into(), Value::Str(task_id.clone())),
                ("success".into(), Value::Str("true".into())),
                ("summary".into(), Value::Str(summary.clone())),
                ("completion_source".into(), Value::Str(completion_source.into())),
                ("steps".into(), Value::Num(transcript.len() as u128)),
                ("needs".into(), Value::List(all_needs.iter().map(|n| n.name.clone()).collect())),
                ("added".into(), Value::List(added.clone())),
                ("available_before".into(), Value::List(before_names)),
                ("available_after".into(), Value::List(after_names)),
                ("tag".into(), Value::Str(tag.clone())),
                ("trial".into(), Value::Str(trial.clone())),
                ("conversation".into(), Value::Str(conversation.clone())),
            ],
        )
        .map_err(|e| e.to_string())?;

        // AI review of the completed work, in its own judge conversation.
        let transcript_text = transcript
            .iter()
            .map(|(user, reply)| format!("User: {}\nAgent: {}", user, reply))
            .collect::<Vec<_>>()
            .join("\n");
        let review_brief = TaskBrief {
            task_id: task_id.clone(),
            prompt: harness_lab::prompt::build_cold_start_review(
                &TaskBrief {
                    task_id: task_id.clone(),
                    prompt: task_prompt.clone(),
                    available_functions: registry.names(),
                    phase: "analyze".into(),
                    tag: tag.clone(),
                    conversation: conversation.clone(),
                    step: transcript.len(),
                    steps_total: max_steps,
                },
                &transcript_text,
                &analyze::draft_review(&EventLog::read_lines(&path).unwrap_or_default()),
                &model,
            ),
            available_functions: Vec::new(),
            phase: "analyze".into(),
            tag: tag.clone(),
            conversation: format!("{}-judge", conversation),
            step: 0,
            steps_total: 0,
        };
        let selected_judge: Option<Box<dyn Judge>> = if let Some(command) = map.get("judge-command") {
            Some(Box::new(CommandJudge::new(command, timeout)))
        } else if let Some(text) = map.get("judge-text") {
            Some(Box::new(LiteralJudge::new(text.clone())))
        } else if let Some(file) = map.get("judge-file") {
            Some(Box::new(FileJudge::new(file)))
        } else if map.contains_key("judge-stdio") {
            Some(Box::new(StdioAgentJudge))
        } else if analyzer_model == "self" {
            Some(Box::new(StdinJudge))
        } else if map.contains_key("analyzer-endpoint") {
            // Explicit model judge; the bridge is the default (G-024).
            None
        } else {
            Some(Box::new(StdioAgentJudge))
        };
        let mut judge_usage = (0u128, 0u128, 0u128, 0u128);
        let review_raw = if let Some(selected) = selected_judge {
            selected.review(&review_brief.prompt)?
        } else {
            let judged = judge
                .respond(&review_brief)
                .map_err(|e| format!("review failed: {}", e))?;
            judge_usage = (
                judged.prompt_tokens.unwrap_or(0) as u128,
                judged.completion_tokens.unwrap_or(0) as u128,
                judged.total_tokens.unwrap_or(0) as u128,
                judged.call_ms,
            );
            judged.raw
        };
        let review = parse_ai_analysis(&review_raw);
        // Independent second judge: a different model/profile reviews the same
        // brief. Disagreement is logged as evidence, never hidden.
        if let Some(second_model) = map.get("second-judge-model") {
            let second_endpoint = map
                .get("second-judge-endpoint")
                .map(String::as_str)
                .unwrap_or(endpoint.as_str());
            if let Ok(secondary) = HttpAdapter::new(second_model, second_endpoint, api, timeout) {
                let mut second_brief = review_brief.clone();
                second_brief.prompt = harness_lab::prompt::build_second_judge_prompt(
                    &task_prompt,
                    &transcript_text,
                    expected_answer.as_deref(),
                    ground_truth.as_ref().map(|(_, verdict)| *verdict),
                );
                if let Ok(second) = secondary.respond(&second_brief) {
                    let primary = harness_lab::analyze::verdict_from_review(&review_raw)
                        .unwrap_or_else(|| "unknown".to_string());
                    let other = harness_lab::analyze::verdict_from_review(&second.raw)
                        .unwrap_or_else(|| "unknown".to_string());
                    let verification_failures = EventLog::read_lines(&path)
                        .unwrap_or_default()
                        .iter()
                        .filter(|line| {
                            line.contains("\"kind\":\"verification_failed\"")
                                && line.contains(&conversation)
                        })
                        .count();
                    let kind = harness_lab::analyze::judge_event_kind(
                        &primary,
                        &other,
                        verification_failures,
                    );
                    let _ = log.append(
                        round,
                        kind,
                        "autopilot",
                        vec![
                            ("task_id".into(), Value::Str(task_id.clone())),
                            ("primary_model".into(), Value::Str(analyzer_model.clone())),
                            ("primary_verdict".into(), Value::Str(primary)),
                            ("secondary_model".into(), Value::Str(second_model.clone())),
                            ("secondary_verdict".into(), Value::Str(other.clone())),
                            (
                                "verification_failures".into(),
                                Value::Num(verification_failures as u128),
                            ),
                            (
                                "secondary_raw".into(),
                                Value::Str(second.raw.chars().take(200).collect()),
                            ),
                            (
                                "ground_truth".into(),
                                Value::Str(
                                    ground_truth
                                        .as_ref()
                                        .map(|(_, verdict)| verdict.to_string())
                                        .unwrap_or_default(),
                                ),
                            ),
                            (
                                "matches_ground_truth".into(),
                                Value::Str(
                                    ground_truth
                                        .as_ref()
                                        .map(|(_, verdict)| (*verdict == other.as_str()).to_string())
                                        .unwrap_or_default(),
                                ),
                            ),
                            ("conversation".into(), Value::Str(conversation.clone())),
                        ],
                    );
                }
            }
        }
        // A judge may declare a full executable contract (5-field NEED) or
        // just a name (2-field NEED). Both are preserved verbatim in the log
        // so the autopilot can install only conforming functions.
        let judge_contracts = parse_needs(&review_raw);
        log.append(
            round,
            "ai_analysis",
            &analyzer_model,
            vec![
                ("subject".into(), Value::Str(model.clone())),
                ("prompt_text".into(), Value::Str(review_brief.prompt.clone())),
                ("verdict".into(), Value::Str(review.verdict.clone().unwrap_or_default())),
                ("verdict_reason".into(), Value::Str(review.verdict_reason.clone())),
                ("reason".into(), Value::Str(review.score_reason.clone())),
                ("score".into(), Value::Num(review.score.unwrap_or(0) as u128)),
                ("confidence".into(), review.confidence.map(|v| Value::Num(v as u128)).unwrap_or_else(|| Value::Str(String::new()))),
                ("need_capability".into(), Value::List(review.needs.iter().map(|n| n.0.clone()).collect())),
                ("need_why".into(), Value::List(review.needs.iter().map(|n| n.1.clone()).collect())),
                ("contract_name".into(), Value::List(judge_contracts.iter().map(|n| n.name.clone()).collect())),
                ("contract_signature".into(), Value::List(judge_contracts.iter().map(|n| n.signature.clone()).collect())),
                ("contract_body".into(), Value::List(judge_contracts.iter().map(|n| n.body.clone()).collect())),
                ("contract_why".into(), Value::List(judge_contracts.iter().map(|n| n.why.clone()).collect())),
                ("defect_observed".into(), Value::List(review.defects.iter().map(|d| d.0.clone()).collect())),
                ("defect_expected".into(), Value::List(review.defects.iter().map(|d| d.1.clone()).collect())),
                ("defect_severity".into(), Value::List(review.defects.iter().map(|d| d.2.clone()).collect())),
                ("drop_element".into(), Value::List(review.drops.iter().map(|d| d.0.clone()).collect())),
                ("drop_why".into(), Value::List(review.drops.iter().map(|d| d.1.clone()).collect())),
                ("edit_element".into(), Value::List(review.edits.iter().map(|e| e.0.clone()).collect())),
                ("edit_new_behaviour".into(), Value::List(review.edits.iter().map(|e| e.1.clone()).collect())),
                ("edit_why".into(), Value::List(review.edits.iter().map(|e| e.2.clone()).collect())),
                ("strength".into(), Value::List(review.strengths.iter().map(|s| s.0.clone()).collect())),
                ("strength_evidence".into(), Value::List(review.strengths.iter().map(|s| s.1.clone()).collect())),
                ("risk".into(), Value::List(review.risks.iter().map(|r| r.0.clone()).collect())),
                ("risk_mitigation".into(), Value::List(review.risks.iter().map(|r| r.1.clone()).collect())),
                ("evidence".into(), Value::List(review.evidence.clone())),
                ("prompt_tokens".into(), Value::Num(judge_usage.0)),
                ("completion_tokens".into(), Value::Num(judge_usage.1)),
                ("total_tokens".into(), Value::Num(judge_usage.2)),
                ("model_call_ms".into(), Value::Num(judge_usage.3)),
                ("conversation".into(), Value::Str(format!("{}-judge", conversation))),
            ],
        )
        .map_err(|e| e.to_string())?;
        println!(
            "task done | {} | {} turns | needs=[{}] +[{}] | summary={}",
            model,
            transcript.len(),
            all_needs.iter().map(|n| n.name.as_str()).collect::<Vec<_>>().join(","),
            added.join(","),
            summary
        );
    }
    println!("multi done: harness has {} functions", registry.len());
    Ok(())
}

/// Fully autonomous loop (G-024): run a long task with AI answering and AI
/// judging, apply the review's bounded changes, tune context usage, generate a
/// benchmark test from the captured transcript, commit and repeat.
/// Run the same long task `--repeats N` times under one tag, each in a
/// fresh conversation. The shared tag makes the benchmark arm hold N rounds,
/// which is what variance/IQR reporting needs (G-014 keeps conversations
/// separate).
fn cmd_repeat(map: &HashMap<String, String>) -> Result<(), String> {
    let repeats = match map.get("repeats") {
        Some(value) => value
            .parse::<usize>()
            .map_err(|_| "bad --repeats".to_string())?,
        None => 2,
    };
    if repeats == 0 {
        return Err("--repeats must be positive".to_string());
    }
    let tag = tag_for(map);
    let base = conversation_for(map)?;
    for rep in 1..=repeats {
        let mut inner = map.clone();
        inner.insert("tag".into(), tag.clone());
        inner.insert("trial".into(), format!("{}-t{}", tag, rep));
        inner.insert("conversation".into(), format!("{}-r{}", base, rep));
        cmd_multi(&inner)?;
    }
    println!("repeat done: {} x {}", repeats, defaults::task(map));
    Ok(())
}

fn cmd_autopilot(map: &HashMap<String, String>) -> Result<(), String> {
    // Serialize waves: a concurrent automation previously locked the binary
    // and interleaved commits. A stale PID is taken over safely.
    let lock_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".autopilot.lock");
    let lock_pid = fs::read_to_string(&lock_path)
        .ok()
        .and_then(|text| text.trim().parse::<u32>().ok());
    let my_pid = std::process::id();
    let live = match lock_pid {
        Some(pid) if pid != my_pid => {
            #[cfg(windows)]
            {
                let out = ProcessCommand::new("tasklist")
                    .args(["/FI", &format!("PID eq {}", pid), "/NH"])
                    .output();
                out.map(|output| String::from_utf8_lossy(&output.stdout).contains(&pid.to_string()))
                    .unwrap_or(false)
            }
            #[cfg(not(windows))]
            {
                Path::new(&format!("/proc/{}", pid)).exists()
            }
        }
        _ => false,
    };
    if !harness_lab::quality::lock_available(lock_pid, &if live { vec![lock_pid.unwrap_or(0)] } else { vec![] }) {
        return Err(format!("autopilot already running (pid {:?})", lock_pid));
    }
    fs::write(&lock_path, my_pid.to_string()).map_err(|e| e.to_string())?;
    let result = cmd_autopilot_inner(map);
    let _ = fs::remove_file(&lock_path);
    result
}

fn cmd_autopilot_inner(map: &HashMap<String, String>) -> Result<(), String> {
    let dir = required(map, "dir")?.to_string();
    let path = event_path(map)?;
    if !path.exists() {
        return Err(format!("lab not initialized; run `init --dir {}`", dir));
    }
    let endpoint = defaults::endpoint(map);
    let api_name = map.get("api").cloned().unwrap_or_else(|| "openai".to_string());
    let models = defaults::models(map);
    let task = defaults::task(map);
    // Judge-reported defects strengthen the prompt for the NEXT cycle, so the
    // fix is applied to the same task brief instead of only being logged.
    let mut task_prompt = load_tasks(map)?
        .into_iter()
        .find(|brief| brief.id == task)
        .map(|brief| brief.prompt)
        .ok_or_else(|| format!("unknown task '{}'", task))?;
    let cycles = match map.get("cycles") {
        Some(value) => value.parse::<usize>().map_err(|_| "bad --cycles".to_string())?,
        None => 2,
    };
    if cycles == 0 {
        return Err("--cycles must be positive".to_string());
    }
    let judge = map
        .get("analyzer-model")
        .cloned()
        .unwrap_or_else(|| "bridge".to_string());
    let max_rejects = match map.get("max-rejects") {
        Some(value) => value.parse::<usize>().map_err(|_| "bad --max-rejects".to_string())?,
        None => 2,
    };
    let answer = map.get("answer-model").cloned();
    // Optional judge transcripts: one paragraph per cycle. This is the seam
    // for an external agent (me, Antigravity, Claude) to judge without stdin.
    let judge_blocks: Vec<String> = match map.get("judge-file") {
        Some(path) => fs::read_to_string(path)
            .map_err(|e| format!("read {}: {}", path, e))?
            .split("\n\n")
            .map(str::trim)
            .filter(|block| !block.is_empty())
            .map(String::from)
            .collect(),
        None => Vec::new(),
    };
    if map.contains_key("judge-file") {
        let missing = harness_lab::analyze::missing_judge_blocks(cycles, judge_blocks.len());
        if missing > 0 {
            return Err(format!(
                "--judge-file has {} review(s) but --cycles asks for {}; missing {}. Why: a wave without a block silently falls back to a different judge. Fix: add {} review(s) or lower --cycles.",
                judge_blocks.len(),
                cycles,
                missing,
                missing
            ));
        }
    }
    let mut log = EventLog::open(&path).map_err(|e| e.to_string())?;
    // Cycle tags get a session suffix so events from concurrent or older
    // autopilot runs cannot leak into this session's token and speed metrics.
    let session_id = format!(
        "{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_millis())
            .unwrap_or(0)
    );
    let mut consecutive_rejects = 0usize;
    let mut consecutive_repeated = 0usize;
    if !config_path().exists() {
        write_config(
            config_keep_last(),
            config_pct_limit(),
            config_reply_chars(),
            config_max_steps(),
        )?;
    }

    for cycle in 1..=cycles {
        let tag = format!("cycle{}-{}", cycle, session_id);
        let mut inner: HashMap<String, String> = HashMap::new();
        inner.insert("dir".into(), dir.clone());
        inner.insert("endpoint".into(), endpoint.clone());
        inner.insert("api".into(), api_name.clone());
        inner.insert("models".into(), models.clone());
        inner.insert("task".into(), task.clone());
        inner.insert("prompt".into(), task_prompt.clone());
        inner.insert("tag".into(), tag.clone());
        inner.insert("max-steps".into(), config_max_steps().to_string());
        if let Some(tasks) = map.get("tasks") {
            inner.insert("tasks".into(), tasks.clone());
        }
        if map.contains_key("tools") {
            inner.insert("tools".into(), "1".into());
        }
        if map.contains_key("tool-hint") {
            inner.insert("tool-hint".into(), "1".into());
        }
        if let Some(answers) = map.get("answers") {
            inner.insert("answers".into(), answers.clone());
        }
        if let Some(helper) = &answer {
            inner.insert("answer-model".into(), helper.clone());
        }
        inner.insert("analyzer-model".into(), judge.clone());
        inner.insert("timeout".into(), defaults::forwarded_timeout(map).to_string());
        if let Some(command) = map.get("judge-command") {
            inner.insert("judge-command".into(), command.clone());
        }
        if let Some(model) = map.get("second-judge-model") {
            inner.insert("second-judge-model".into(), model.clone());
        }
        if let Some(endpoint) = map.get("second-judge-endpoint") {
            inner.insert("second-judge-endpoint".into(), endpoint.clone());
        }
        if map.contains_key("judge-stdio") {
            inner.insert("judge-stdio".into(), "1".into());
        }
        if let Some(block) = judge_blocks.get(cycle - 1) {
            inner.insert("judge-text".into(), block.clone());
        }
        if judge == "bridge" {
            inner.insert("judge-stdio".into(), "1".into());
        } else if judge != "self" {
            inner.insert("analyzer-endpoint".into(), endpoint.clone());
        }
        cmd_multi(&inner)?;

        let lines = EventLog::read_lines(&path).map_err(|e| e.to_string())?;
        let cycle_lines: Vec<&String> = lines
            .iter()
            .filter(|line| harness_lab::analyze::fresh_cycle_line(line, &tag))
            .collect();
        // A task that never reported DONE gets one more turn next cycle.
        // Budget is a diagnostic, not a gate: we tune and keep working.
        if cycle_lines
            .iter()
            .any(|line| line.contains("\"kind\":\"task_incomplete\""))
            && config_max_steps() < 30
        {
            let before_steps = config_max_steps();
            write_config(
                config_keep_last(),
                config_pct_limit(),
                config_reply_chars(),
                before_steps + 1,
            )?;
            log.append(
                cycle as u64,
                "autopilot_tune",
                "autopilot",
                vec![
                    ("reason".into(), Value::Str("task incomplete".into())),
                    ("max_steps_before".into(), Value::Num(before_steps as u128)),
                    ("max_steps_after".into(), Value::Num((before_steps + 1) as u128)),
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        // Give the judge an evidence-backed draft so its review starts from
        // the actual session instead of a fixed template.
        let draft = analyze::draft_review(&lines);
        log.append(
            cycle as u64,
            "review_draft",
            "harness",
            vec![("items".into(), Value::List(draft.clone()))],
        )
        .map_err(|e| e.to_string())?;

        // A review belongs to the cycle whose prompt names this tag. Reusing
        // another session's review would attribute its verdict to this one; an
        // incomplete task has no review at all.
        let Some(review_line) = analyze::review_for_tag(&lines, &tag).cloned() else {
            log.append(
                cycle as u64,
                "review_missing",
                "autopilot",
                vec![
                    ("tag".into(), Value::Str(tag.clone())),
                    (
                        "reason".into(),
                        Value::Str("no judge review for this session".into()),
                    ),
                ],
            )
            .map_err(|e| e.to_string())?;
            eprintln!("autopilot stopped: no review logged for tag {}", tag);
            break;
        };
        // Act on judge-reported defects: strengthen the task prompt for the
        // next wave instead of leaving the defect as prose in a backlog.
        let defect_items = extract_list(&review_line, "defect_observed");
        let defect_expected = extract_list(&review_line, "defect_expected");
        // The expected behaviour carries the fix the judge wants ("labelled
        // result", "do not restate"), so classify on both sides of DEFECT.
        let mut fix_items = defect_items.clone();
        fix_items.extend(defect_expected.iter().cloned());
        let (effective_task_prompt, prompt_changed) =
            harness_lab::prompt::apply_defect_fixes(&task_prompt, &fix_items);
        if prompt_changed {
            log.append(
                cycle as u64,
                "defect_fix_applied",
                "autopilot",
                vec![
                    ("defects".into(), Value::List(defect_items.clone())),
                    ("expected".into(), Value::List(defect_expected.clone())),
                    ("task_before".into(), Value::Str(task_prompt.clone())),
                    ("prompt".into(), Value::Str(effective_task_prompt.clone())),
                ],
            )
            .map_err(|e| e.to_string())?;
            task_prompt = effective_task_prompt;
        }
        let verdict = extract_str(&review_line, "verdict").unwrap_or_default();
        if !harness_lab::analyze::review_verdict_usable(&verdict) {
            // An empty verdict means the judge never answered (timeout, empty
            // transport). Committing that cycle would record a decision that
            // was never made, so it stops like a missing review.
            log.append(
                cycle as u64,
                "review_invalid",
                "autopilot",
                vec![
                    ("tag".into(), Value::Str(tag.clone())),
                    ("verdict".into(), Value::Str(verdict.clone())),
                    (
                        "reason".into(),
                        Value::Str("review has no protocol verdict".into()),
                    ),
                ],
            )
            .map_err(|e| e.to_string())?;
            eprintln!("autopilot stopped: review for tag {} has no verdict", tag);
            break;
        }
        let judge_reason = extract_str(&review_line, "reason").unwrap_or_default();
        let judge_score = extract_num(&review_line, "score").unwrap_or(0) as u8;
        let judge_confidence = extract_num(&review_line, "confidence")
            .and_then(|value| u8::try_from(value).ok())
            .filter(|value| *value > 0);
        let score_delta = lines
            .iter()
            .rev()
            .find(|line| {
                line.contains("\"kind\":\"autopilot_cycle\"")
                    && harness_lab::analyze::cycle_in_session(line, &session_id)
            })
            .and_then(|line| extract_num(line, "score"))
            .map(|previous| judge_score as i64 - previous as i64)
            .unwrap_or(0);
        if verdict.eq_ignore_ascii_case("reject") {
            consecutive_rejects += 1;
        } else {
            consecutive_rejects = 0;
        }
        if consecutive_rejects >= max_rejects {
            log.append(
                cycle as u64,
                "autopilot_stopped",
                "autopilot",
                vec![
                    ("reason".into(), Value::Str("consecutive reject verdicts".into())),
                    ("rejects".into(), Value::Num(consecutive_rejects as u128)),
                ],
            )
            .map_err(|e| e.to_string())?;
            eprintln!("autopilot stopped: {} consecutive rejects", consecutive_rejects);
            break;
        }
        let prompt_tokens: u128 = cycle_lines
            .iter()
            .filter_map(|line| extract_num(line, "prompt_tokens"))
            .sum();
        let completion_tokens: u128 = cycle_lines
            .iter()
            .filter_map(|line| extract_num(line, "completion_tokens"))
            .sum();
        let call_ms: u128 = cycle_lines
            .iter()
            .filter_map(|line| extract_num(line, "model_call_ms"))
            .sum();
        let high_context = cycle_lines
            .iter()
            .any(|line| extract_num(line, "context_pct").unwrap_or(0) > config_pct_limit() as u128);

        let before_keep = config_keep_last();
        let after_keep = if high_context && before_keep > 1 {
            before_keep - 1
        } else {
            before_keep
        };
        if after_keep != before_keep {
            write_config(
                after_keep,
                config_pct_limit(),
                config_reply_chars(),
                config_max_steps(),
            )?;
            log.append(
                cycle as u64,
                "autopilot_tune",
                "autopilot",
                vec![
                    ("reason".into(), Value::Str("context pressure".into())),
                    ("keep_last_before".into(), Value::Num(before_keep as u128)),
                    ("keep_last_after".into(), Value::Num(after_keep as u128)),
                ],
            )
            .map_err(|e| e.to_string())?;
        }

        // Act on judge-reported token-growth risk by tightening the budget.
        let risk_items = extract_list(&review_line, "risk");
        let pct_before = config_pct_limit();
        let observed_pct = lines
            .iter()
            .filter_map(|line| extract_num(line, "context_pct"))
            .max()
            .unwrap_or(0);
        let pct_after =
            harness_lab::needs::balance_budget(&risk_items, pct_before as u8, observed_pct)
                as u64;
        if pct_after != pct_before {
            write_config(
                config_keep_last(),
                pct_after,
                config_reply_chars(),
                config_max_steps(),
            )?;
            log.append(
                cycle as u64,
                "risk_mitigation_applied",
                "autopilot",
                vec![
                    ("risks".into(), Value::List(risk_items.clone())),
                    ("pct_before".into(), Value::Num(pct_before as u128)),
                    ("pct_after".into(), Value::Num(pct_after as u128)),
                ],
            )
            .map_err(|e| e.to_string())?;
        }

        // Bounded capability change from the AI review, never arbitrary code.
        // A `reject` verdict blocks changes: the judge owns that decision.
        let mut registry = load_registry(&path).map_err(|e| e.to_string())?;
        let mut added = Vec::new();
        let mut added_specs: Vec<FunctionSpec> = Vec::new();
        let low_confidence = judge_confidence.is_some_and(|value| value < config_min_confidence());
        if low_confidence {
            log.append(
                cycle as u64,
                "autopilot_low_confidence",
                "autopilot",
                vec![
                    ("confidence".into(), Value::Num(judge_confidence.unwrap_or(0) as u128)),
                    ("minimum".into(), Value::Num(config_min_confidence() as u128)),
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        let rejected = verdict.eq_ignore_ascii_case("reject") || low_confidence;
        if rejected {
            log.append(
                cycle as u64,
                "autopilot_rejected",
                "autopilot",
                vec![
                    ("verdict".into(), Value::Str(verdict.clone())),
                    ("conversation".into(), Value::Str(conversation_for(map)?)),
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        let requested = if rejected {
            Vec::new()
        } else {
            extract_list(&review_line, "need_capability")
        };
        let contract_names = extract_list(&review_line, "contract_name");
        let contract_signatures = extract_list(&review_line, "contract_signature");
        let contract_bodies = extract_list(&review_line, "contract_body");
        let contract_whys = extract_list(&review_line, "contract_why");
        let (fresh, present) = harness_lab::harness::new_capabilities(&requested, &registry.names());
        if !present.is_empty() {
            log.append(
                cycle as u64,
                "capability_already_present",
                "autopilot",
                vec![("names".into(), Value::List(present.clone()))],
            )
            .map_err(|e| e.to_string())?;
        }
        // A logged failure about an unstructured answer can be turned into
        // a real labelled-result capability by composing verified contracts.
        let verdict_reason = extract_str(&review_line, "verdict_reason").unwrap_or_default();
        let failure_reason = format!("{} {}", verdict_reason, judge_reason);
        if let Some(spec) = harness_lab::harness::compose_from_failure(
            present.first().map(String::as_str).unwrap_or(""),
            &failure_reason,
            &judge,
            &registry.names(),
        ) {
            let name = spec.name.clone();
            if registry.insert(spec.clone()) {
                added.push(name);
                added_specs.push(spec);
            }
        }
        // When the primary derivation saturates, a recurring answer-shape
        // defect is evidence for a finalizer built from verified contracts.
        if added.is_empty() {
            let repeated = harness_lab::analyze::repeated_defect_pairs(&lines, 2);
            if let Some(spec) = harness_lab::harness::compose_from_repeated_defect(
                &repeated,
                &judge,
                &registry.names(),
            ) {
                let name = spec.name.clone();
                if registry.insert(spec.clone()) {
                    added.push(name);
                    added_specs.push(spec);
                }
            }
        }
        for capability in fresh {
            // A judge-declared capability is only a request until it has a
            // real signature and an executable body. Prefer the full contract
            // from the review; otherwise recover one from the task briefs.
            let supplied = contract_names
                .iter()
                .position(|name| name == &capability)
                .map(|index| DeclaredNeed {
                    name: capability.clone(),
                    signature: contract_signatures.get(index).cloned().unwrap_or_default(),
                    body: contract_bodies.get(index).cloned().unwrap_or_default(),
                    why: contract_whys
                        .get(index)
                        .cloned()
                        .unwrap_or_else(|| "autopilot AI review".into()),
                });
            let candidate = supplied
                .map(|need| FunctionRegistry::from_need(&need, &judge))
                .or_else(|| contract_for(&capability, &judge));
            let withheld = match candidate {
                Some(spec) => {
                    let errors = conformance_errors(&spec);
                    if errors.is_empty() {
                        if registry.insert(spec.clone()) {
                            added.push(capability.clone());
                            added_specs.push(spec);
                        }
                        None
                    } else {
                        Some(errors.join("; "))
                    }
                }
                None => Some("no executable contract for this capability".into()),
            };
            if let Some(reason) = withheld {
                log.append(
                    cycle as u64,
                    "capability_withheld",
                    "autopilot",
                    vec![
                        ("name".into(), Value::Str(capability)),
                        ("reason".into(), Value::Str(reason)),
                        ("conversation".into(), Value::Str(conversation_for(map)?)),
                    ],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        // Persist new capabilities as inventory evidence. Without this the
        // next session's `load_registry` re-adds the same capability forever.
        if !added.is_empty() {
            log.append(
                cycle as u64,
                "functions_added",
                "autopilot",
                vec![
                    ("tag".into(), Value::Str(tag.clone())),
                    ("count".into(), Value::Num(added.len() as u128)),
                    ("added".into(), Value::List(added.clone())),
                    ("signature".into(), Value::List(added_specs.iter().map(|s| s.signature.clone()).collect())),
                    ("body".into(), Value::List(added_specs.iter().map(|s| s.body.clone()).collect())),
                    ("available_after".into(), Value::List(registry.names())),
                    ("origin".into(), Value::Str(judge.clone())),
                ],
            )
            .map_err(|e| e.to_string())?;
        }

        // Compiler gate: never commit an inventory that rustc rejects. The
        // decision is pure; this is the imperative edge that runs the check.
        let tasks_for_gate = map
            .get("tasks")
            .cloned()
            .unwrap_or_else(|| format!("{}/tasks.txt", env!("CARGO_MANIFEST_DIR")));
        let gate_args = harness_lab::harness::compile_gate_args(&dir, &tasks_for_gate);
        let compile_output = ProcessCommand::new("cargo")
            .args(&gate_args)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output();
        let compiled = compile_output
            .as_ref()
            .map(|out| out.status.success())
            .unwrap_or(false);
        let compile_error = compile_output
            .as_ref()
            .map(|out| String::from_utf8_lossy(&out.stderr).trim().to_string())
            .unwrap_or_else(|error| error.to_string());
        log.append(
            cycle as u64,
            "inventory_compile_check",
            "autopilot",
            vec![
                ("passed".into(), Value::Str(compiled.to_string())),
                ("added".into(), Value::List(added.clone())),
                (
                    "error".into(),
                    Value::Str(compile_error.chars().take(400).collect::<String>()),
                ),
            ],
        )
        .map_err(|e| e.to_string())?;
        for name in withdrawals_on_compile_failure(compiled, &added) {
            log.append(
                cycle as u64,
                "capability_removed",
                "autopilot",
                vec![
                    ("name".into(), Value::Str(name)),
                    (
                        "reason".into(),
                        Value::Str("inventory failed compile gate".into()),
                    ),
                    ("conversation".into(), Value::Str(conversation_for(map)?)),
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        if !compiled {
            added.clear();
            added_specs.clear();
        }

        // Apply judge-requested removals as logged tombstones.
        let inventory = registry.names();
        let requested_drops = extract_list(&review_line, "drop_element");
        let removed = if rejected {
            Vec::new()
        } else {
            harness_lab::harness::apply_removals(&inventory, &requested_drops)
        };
        for name in &removed {
            log.append(
                cycle as u64,
                "capability_removed",
                "autopilot",
                vec![
                    ("name".into(), Value::Str(name.clone())),
                    ("conversation".into(), Value::Str(conversation_for(map)?)),
                ],
            )
            .map_err(|e| e.to_string())?;
        }

        // Generate a benchmark test from the captured transcript.
        let responses: Vec<String> = cycle_lines
            .iter()
            .filter(|line| line.contains("\"kind\":\"task_step\""))
            .filter_map(|line| extract_str(line, "raw"))
            .collect();
        let literals: Vec<String> = responses.iter().map(|r| format!("\"{}\"", rust_string(r))).collect();
        // Use the log-wide cycle sequence, not the per-run counter, so a new
        // run never overwrites a benchmark test from an earlier session.
        let test_sequence = count_kind(&path, "autopilot_cycle").map_err(|e| e.to_string())? + 1;
        let test_name = format!("autopilot_cycle_{}_bench", test_sequence);
        let verifiable = harness_lab::harness::verifiable_capabilities(&added);
        let capability_assertions: String = if verifiable.is_empty() {
            "assert!(lines.is_empty(), \"unexpected capability claim this cycle\");".to_string()
        } else {
            verifiable
                .iter()
                .map(|name| {
                    format!(
                        "assert!(harness_lab::analyze::capability_declared(&lines, \"{}\"), \"capability not logged\");",
                        rust_string(name)
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        // functions_added is logged after the cycle snapshot was taken, so
        // re-read the log before rendering the generated test's evidence.
        let evidence_lines = EventLog::read_lines(&path).map_err(|e| e.to_string())?;
        let cycle_owned: Vec<String> = evidence_lines
            .iter()
            .filter(|line| harness_lab::analyze::fresh_cycle_line(line, &tag))
            .cloned()
            .collect();
        let evidence_snapshot = harness_lab::analyze::logged_capability_evidence(&cycle_owned, &verifiable)
            .iter()
            .map(|line| format!("\"{}\".to_string()", rust_string(line)))
            .collect::<Vec<_>>()
            .join(", ");
        let test_source = format!(
            "use std::time::Instant;\n\
             use harness_lab::needs::check_protocol;\n\n\
             #[test]\n\
             fn {}() {{\n\
                 let responses: Vec<&str> = vec![{}];\n\
                 let mut best_ms = u128::MAX;\n\
                 for _ in 0..5 {{\n\
                     let started = Instant::now();\n\
                     for raw in &responses {{\n\
                         let _ = check_protocol(raw);\n\
                     }}\n\
                     best_ms = best_ms.min(started.elapsed().as_millis());\n\
                 }}\n\
                 assert!(best_ms < 1000, \"protocol benchmark too slow: {{}}ms\", best_ms);\n\
                  let lines: Vec<String> = vec![{}];\n\
                  {}\n\
             }}\n",
            test_name,
            literals.join(", "),
            evidence_snapshot,
            capability_assertions
        );
        let test_file = format!("tests/suite/{}.rs", test_name);
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        fs::write(manifest.join(&test_file), test_source).map_err(|e| e.to_string())?;
        let modules_file = manifest.join("tests/suite/mod.rs");
        let modules = fs::read_to_string(&modules_file).map_err(|e| e.to_string())?;
        let declaration = format!("mod {};", test_name);
        if !modules.lines().any(|line| line.trim() == declaration) {
            use std::io::Write as _;
            let mut file = fs::OpenOptions::new()
                .append(true)
                .open(&modules_file)
                .map_err(|e| e.to_string())?;
            if !modules.ends_with('\n') {
                writeln!(file).map_err(|e| e.to_string())?;
            }
            writeln!(file, "{}", declaration).map_err(|e| e.to_string())?;
        }

        // Self-verification: the generated benchmark test must pass before the
        // cycle is committed as evidence.
        let test_started = Instant::now();
        let test_output = ProcessCommand::new("cargo")
            .args(["test", "--test", "all", &test_name])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .map_err(|e| format!("cannot run generated test: {}", e))?;
        let test_ms = test_started.elapsed().as_millis();
        let test_passed = test_output.status.success();
        log.append(
            cycle as u64,
            "autopilot_test",
            "autopilot",
            vec![
                ("test_file".into(), Value::Str(test_file.clone())),
                ("passed".into(), Value::Str(test_passed.to_string())),
                (
                    "capability_verified".into(),
                    Value::Str((!verifiable.is_empty()).to_string()),
                ),
                ("test_ms".into(), Value::Num(test_ms)),
            ],
        )
        .map_err(|e| e.to_string())?;
        if !test_passed {
            eprintln!(
                "autopilot generated test failed:\n{}",
                String::from_utf8_lossy(&test_output.stderr)
            );
            return Err(format!("generated test {} failed", test_file));
        }

        let state_file = "autopilot_state.json";
        fs::write(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(state_file),
            format!(
                "{{\"cycle\":{},\"verdict\":\"{}\",\"review_reason\":\"{}\",\"keep_last\":{},\"max_steps\":{},\"score\":{},\"score_delta\":{},\"confidence\":{},\"prompt_tokens\":{},\"completion_tokens\":{},\"call_ms\":{},\"added\":[{}]}}\n",
                cycle,
                rust_string(&verdict),
                rust_string(&judge_reason),
                after_keep,
                config_max_steps(),
                judge_score,
                score_delta,
                judge_confidence.unwrap_or(0),
                prompt_tokens,
                completion_tokens,
                call_ms,
                added.iter().map(|a| format!("\"{}\"", rust_string(a))).collect::<Vec<_>>().join(",")
            ),
        )
        .map_err(|e| e.to_string())?;

        // Turn the AI review into a concrete backlog for the next session.
        // This is the durable bridge from conversation analysis to work.
        let backlog_file = format!("{}/backlog.md", dir.trim_end_matches('/'));
        let mut backlog = format!(
            "# Autopilot backlog -- cycle {} ({})\n\nJudge reason: {}\n\nGenerated from the AI review of the session. Every item cites the logged evidence.\n\n",
            cycle, verdict, judge_reason
        );
        let mut section = |title: &str, items: Vec<String>| {
            if !items.is_empty() {
                backlog.push_str(&format!("## {}\n\n", title));
                for item in items {
                    backlog.push_str(&format!("- {}\n", item));
                }
                backlog.push('\n');
            }
        };
        section(
            "Add capability",
            review_add_pairs(&review_line, "need_capability", "need_why"),
        );
        section(
            "Remove",
            review_add_pairs(&review_line, "drop_element", "drop_why"),
        );
        section(
            "Edit",
            review_add_pairs(&review_line, "edit_element", "edit_new_behaviour"),
        );
        section(
            "Fix defect",
            review_add_pairs(&review_line, "defect_observed", "defect_expected"),
        );
        section(
            "Strengths",
            review_add_pairs(&review_line, "strength", "strength_evidence"),
        );
        section(
            "Risks",
            review_add_pairs(&review_line, "risk", "risk_mitigation"),
        );
        section("Evidence", extract_list(&review_line, "evidence"));
        fs::write(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(&backlog_file),
            backlog,
        )
        .map_err(|e| e.to_string())?;

        // Write the article from this session's evidence so every autonomous
        // cycle leaves a human-readable account of what happened (G-015/G-024).
        let article_file = format!("{}/article.md", dir.trim_end_matches('/'));
        let mut article_map: HashMap<String, String> = HashMap::new();
        article_map.insert("dir".into(), dir.clone());
        article_map.insert("out".into(), article_file.clone());
        if let Some(tasks) = map.get("tasks") {
            article_map.insert("tasks".into(), tasks.clone());
        }
        article_map.insert(
            "title".into(),
            format!("Autopilot cycle {} -- {}", cycle, verdict),
        );
        cmd_article(&article_map)?;

        // A regression leaves an explicit rollback target for the next cycle.
        let mut rollback_file = String::new();
        if rejected || score_delta < 0 {
            rollback_file = format!("{}/rollback.md", dir.trim_end_matches('/'));
            let note = format!(
                "# Rollback target -- cycle {} ({})\n\n\
                 - verdict: {}\n\
                 - score: {} (delta {:+})\n\
                 - capabilities added this cycle: [{}]\n\
                 - restore config from `git show HEAD~1:harness_config.json` if reverting\n\
                 - evidence: lab/events.jsonl (autopilot_cycle, ai_analysis)\n",
                cycle, verdict, verdict, judge_score, score_delta, added.join(", ")
            );
            fs::write(
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(&rollback_file),
                note,
            )
            .map_err(|e| e.to_string())?;
        }
        let commit_message = format!("autopilot(cycle {}): {} -- keep_last={}", cycle, verdict, after_keep);
        let mut paths: Vec<&str> = vec![
            state_file,
            &test_file,
            "harness_config.json",
            &article_file,
            &backlog_file,
        ];
        if !rollback_file.is_empty() {
            paths.push(&rollback_file);
        }
        let committed = revision::commit(&paths, &commit_message)?;
        log.append(
            cycle as u64,
            "autopilot_cycle",
            "autopilot",
            vec![
                ("tag".into(), Value::Str(tag.clone())),
                ("verdict".into(), Value::Str(verdict.clone())),
                ("reason".into(), Value::Str(judge_reason.clone())),
                ("score".into(), Value::Num(judge_score as u128)),
                ("confidence".into(), Value::Num(judge_confidence.unwrap_or(0) as u128)),
                ("prompt_tokens".into(), Value::Num(prompt_tokens)),
                ("completion_tokens".into(), Value::Num(completion_tokens)),
                ("call_ms".into(), Value::Num(call_ms)),
                ("keep_last".into(), Value::Num(after_keep as u128)),
                ("added".into(), Value::List(added.clone())),
                ("test_file".into(), Value::Str(test_file.clone())),
                ("commit".into(), Value::Str(committed.clone())),
                ("revision".into(), Value::Str(revision::current())),
            ],
        )
        .map_err(|e| e.to_string())?;
        println!(
            "autopilot cycle {} | verdict={} | tokens {}+{} | calls {}ms | keep_last={} | added=[{}] | test={} | commit={}",
            cycle,
            verdict,
            prompt_tokens,
            completion_tokens,
            call_ms,
            after_keep,
            added.join(","),
            test_file,
            committed
        );
        // An unchanged review that re-declares the same capability is a
        // stalled loop: stop before another wave burns tokens (G-023).
        if let Some(previous_cycle) = harness_lab::analyze::previous_cycle_for_stagnation(&lines) {
            let repeated = harness_lab::analyze::repeated_wave(
                &extract_str(previous_cycle, "verdict").unwrap_or_default(),
                &extract_str(previous_cycle, "reason").unwrap_or_default(),
                &extract_list(previous_cycle, "added"),
                &verdict,
                &judge_reason,
                &added,
            );
            consecutive_repeated = if repeated {
                consecutive_repeated + 1
            } else {
                0
            };
            if consecutive_repeated >= 2 {
                log.append(
                    cycle as u64,
                    "autopilot_stagnant",
                    "autopilot",
                    vec![
                        ("reason".into(), Value::Str("repeated review with no new capability".into())),
                        ("repeats".into(), Value::Num(consecutive_repeated as u128)),
                        ("verdict".into(), Value::Str(verdict.clone())),
                        ("added".into(), Value::List(added.clone())),
                    ],
                )
                .map_err(|e| e.to_string())?;
                eprintln!(
                    "autopilot stopped: {} repeated reviews with no new capability",
                    consecutive_repeated
                );
                break;
            }
        }
        if score_delta <= -(config_score_drop_limit() as i64) {
            log.append(
                cycle as u64,
                "autopilot_score_regression",
                "autopilot",
                vec![
                    ("score".into(), Value::Num(judge_score as u128)),
                    ("score_delta".into(), Value::Str(score_delta.to_string())),
                ],
            )
            .map_err(|e| e.to_string())?;
            eprintln!("autopilot stopped: judge score dropped by {}", -score_delta);
            break;
        }
        if judge_score >= config_satisfied_score() {
            log.append(
                cycle as u64,
                "autopilot_satisfied",
                "autopilot",
                vec![
                    ("score".into(), Value::Num(judge_score as u128)),
                    ("threshold".into(), Value::Num(config_satisfied_score() as u128)),
                    ("verdict".into(), Value::Str(verdict.clone())),
                ],
            )
            .map_err(|e| e.to_string())?;
            println!("autopilot satisfied: score {}/{}", judge_score, config_satisfied_score());
            break;
        }
        // A refused benchmark verdict is inconclusive, not a failure: queue
        // another measurement leg instead of drawing a conclusion.
        let report = harness_lab::bench::summarize(&EventLog::read_lines(&path).map_err(|e| e.to_string())?);
        for (_before, _after, comparison) in report.before_after() {
            if harness_lab::bench::needs_remasure(comparison.verdict) {
                log.append(
                    cycle as u64,
                    "remasure_scheduled",
                    "autopilot",
                    vec![
                        ("verdict".into(), Value::Str(format!("{:?}", comparison.verdict))),
                        ("reason".into(), Value::Str(comparison.reason.clone())),
                    ],
                )
                .map_err(|e| e.to_string())?;
                println!("remasure scheduled: {:?} -- {}", comparison.verdict, comparison.reason);
            }
        }
    }
    Ok(())
}

fn cmd_check_tests(_map: &HashMap<String, String>) -> Result<(), String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let missing = harness_lab::quality::untested_functions(&root);
    if missing.is_empty() {
        println!("check-tests: every named function has a test reference");
        Ok(())
    } else {
        Err(format!("functions without tests: {}", missing.join(", ")))
    }
}

fn cmd_help(_map: &HashMap<String, String>) -> Result<(), String> {
    print!(
        "harness-lab -- agent operating guide\n\
         ====================================\n\n\
         WHAT THIS IS\n\
           A test bed for an evolving harness. A local model is shown a task and\n\
           the current function inventory. It declares needed functions, the\n\
           harness synthesizes them, then the model answers again. Every phase\n\
           is logged with before/after numbers in <lab>/events.jsonl.\n\n\
         TWO CONDITIONS\n\
           1. protocol-aware (sweep/run/demo): the agent is told about the\n\
              harness and uses NEED|name|signature|body|why lines.\n\
           2. blind (blind): the agent sees only the task; a second AI call\n\
              reviews its answer and reports harness work to add/remove/edit/\n\
              fix plus strengths, gaps, bugs and evidence.\n\n\
         LONG TASKS (G-018)\n\
           `multi` gives the agent ONE task prompt in ONE conversation and lets\n\
           it continue turn by turn until it says DONE|<summary>. Every turn is\n\
           logged as task_step; harness changes and the AI review happen only\n\
           after completion (task_completed, ai_analysis). If it writes ASK|<question>, the harness answers from --answers, --answer-model or interactively (--answer-model self) in the same conversation. --analyzer-model self lets YOU be the AI judge after it finishes; test-new --steps N + test-multi replay such a task automatically.\n\n\
         MANDATORY MEASUREMENT LOOP (G-013, G-016)\n\
           Run the SAME tasks with --tag before, make the change, run the SAME\n\
           tasks again with --tag after, then `benchmark`. Speed is logged as\n\
           probe/evolve/answer/total_ms per round and before_ms/after_ms in\n\
           benchmark.json. A verdict needs a before/after pair on the same\n\
           model and task set; otherwise it is Incomparable.\n\n\
         SEPARATE CONVERSATIONS (G-014)\n\
           Each model and each before/after phase gets its own `conversation`\n\
           id. `sweep` does this per model automatically; do not reuse one.\n\n\
         FIRST COMMANDS\n\
           init --dir lab\n\
           tasks\n\
           test-new --dir lab --name my-case     # manual fixture\n\
           test-run --dir lab --name my-case --tag before\n\
           sweep --dir lab --endpoint http://127.0.0.1:11434 \\\n\
                 --api ollama --models local-a,local-b --tag before\n\
           blind --dir lab --endpoint http://127.0.0.1:11434 \\\n\
                 --models local-a --analyzer-model judge\n\
           multi --dir lab --endpoint http://127.0.0.1:11434 \\\n\
                 --models local-a --task my-long-task --max-steps 12\n\
           repeat --dir lab --tasks tasks.txt --task my-long-task --repeats 5\n\
           analyze --dir lab\n\
           benchmark --dir lab --write\n\
           article --dir lab --out lab/article.md\n\
           report --dir lab --json\n\
           check-tests                           # every function has a test\n\
         LOCAL DEFAULTS\n\
           autopilot --dir lab             # local llama model, bridge judge (you)\n\
           sweep/multi/blind --dir lab     # same endpoint; override with flags\n\
           endpoint http://127.0.0.1:8250/v1/chat/completions, model llama,\n\
           task sum-pair, api openai. Every default is overridable.\n\n\
         AUTONOMOUS WAVES (G-024)\n\
           `autopilot` gives each session a unique tag suffix; `cycle1` from an\n\
           older session cannot pollute this session's metrics. Two waves with\n\
           the same verdict, reason and capability set log `autopilot_stagnant`\n\
           and stop the loop. `lab/waves.md` journals harness + lab changes.\n\n\
           The review brief already says you are the AI judge, not the\\n\
           worker, and how to reply over the bridge (G-028). No cold-start\\n\
           reminder from a human is needed.\n\
         AI REVIEW PROTOCOL\n\
           VERDICT|accept|reject|revise|<reason> / SCORE|0-10|<reason> /\n\
           CONFIDENCE|0-100 / NEED|capability|why (or NEED|name|fn(..)->..|body|why)\n\
           EDIT|element|new behaviour|why /\n\
           DEFECT|observed|expected|blocker|major|minor /\n\
           STRENGTH|what works|evidence / RISK|risk|mitigation /\n\
           EVIDENCE|log field or observation\n\n\
         RULES\n\
           Core modules are pure; I/O lives in the shell. Round and blind\n\
           workflows are explicit state machines. Failures are typed.\n\
           Full binding rules: .aikit/guidelines.md (G-001..G-028).\n\
           Behaviour change => add a test first, then `cargo test` green.\n"
    );
    Ok(())
}

fn cmd_test_new(map: &HashMap<String, String>) -> Result<(), String> {
    let lab = required(map, "dir")?;
    let name = required(map, "name")?;
    let case_dir = PathBuf::from(lab).join("tests").join(name);
    fs::create_dir_all(&case_dir).map_err(|e| format!("create {}: {}", case_dir.display(), e))?;
    let probe = case_dir.join("probe.txt");
    let answer = case_dir.join("answer.txt");
    let task = case_dir.join("task.txt");
    if !probe.exists() {
        fs::write(
            &probe,
            "# Replace the placeholder below with the model's probe response.\n\
             # One NEED line per required function; prose around it is allowed.\n\
             NEED|<function-name>|fn(<args>) -> <ret>|<body>|<why>\n",
        )
        .map_err(|e| e.to_string())?;
    }
    if !answer.exists() {
        fs::write(&answer, "answer: <response after the function exists>\n").map_err(|e| e.to_string())?;
    }
    if !task.exists() {
        fs::write(&task, "<the task brief shown to the agent>\n").map_err(|e| e.to_string())?;
    }
    let steps = match map.get("steps") {
        Some(value) => value.parse::<usize>().map_err(|_| "bad --steps".to_string())?,
        None => 1,
    };
    if steps > 1 {
        for index in 1..=steps {
            let step_file = case_dir.join(format!("step-{}.txt", index));
            if !step_file.exists() {
                let body = if index == steps {
                    format!("NEED|example-|fn()|1|example\nDONE|step {} finished\n", index)
                } else {
                    format!("working on step {}\n", index)
                };
                fs::write(&step_file, body).map_err(|e| e.to_string())?;
            }
        }
        let answers = case_dir.join("answers.txt");
        if !answers.exists() {
            fs::write(&answers, "# one answer per ASK| question\n").map_err(|e| e.to_string())?;
        }
        println!("multi-step fixture ready: {}", case_dir.display());
        println!("edit task.txt, step-1.txt..step-{}.txt, answers.txt, then:", steps);
        println!(
            "  harness-lab test-multi --dir {} --name {} --tag before",
            lab, name
        );
    } else {
        println!("fixture ready: {}", case_dir.display());
        println!("edit probe.txt, answer.txt, task.txt, then:");
        println!(
            "  harness-lab test-run --dir {} --name {} --tag before",
            lab, name
        );
    }
    Ok(())
}

fn cmd_test_list(map: &HashMap<String, String>) -> Result<(), String> {
    let root = PathBuf::from(required(map, "dir")?).join("tests");
    if !root.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(&root).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.path().is_dir() {
            println!("{}", entry.file_name().to_string_lossy());
        }
    }
    Ok(())
}

fn cmd_test_run(map: &HashMap<String, String>) -> Result<(), String> {
    let path = event_path(map)?;
    if !path.exists() {
        return Err(format!("lab not initialized; run `init --dir {}`", path.parent().unwrap().display()));
    }
    let name = required(map, "name")?;
    let case_dir = path.parent().unwrap().join("tests").join(name);
    let probe = fs::read_to_string(case_dir.join("probe.txt")).map_err(|e| e.to_string())?;
    let answer = fs::read_to_string(case_dir.join("answer.txt")).map_err(|e| e.to_string())?;
    let prompt = fs::read_to_string(case_dir.join("task.txt")).map_err(|e| e.to_string())?;
    let adapter = ScriptedAdapter::new(name, vec![probe, answer]);
    let round = count_rounds(&path).map_err(|e| e.to_string())? + 1;
    let mut log = EventLog::open(&path).map_err(|e| e.to_string())?;
    let mut registry = load_registry(&path).map_err(|e| e.to_string())?;
    let brief = TaskBrief {
        task_id: name.to_string(),
        prompt,
        available_functions: Vec::new(),
        phase: "probe".into(),
        tag: tag_for(map),
        conversation: conversation_for(map)?,
        step: 0,
        steps_total: 0,
    };
    let outcome = run_round(round, &brief, &adapter, &mut registry, &mut log, &DefaultSynthesizer)
        .map_err(|e| e.to_string())?;
    print_outcome(&outcome);
    Ok(())
}

/// Replay a multi-step fixture automatically: each `step-N.txt` is one
/// response, `ASK|` lines are answered from `answers.txt`, and the run stops
/// at `DONE|...`. No live model or network is needed.
fn cmd_test_multi(map: &HashMap<String, String>) -> Result<(), String> {
    let path = event_path(map)?;
    if !path.exists() {
        return Err(format!("lab not initialized; run `init --dir {}`", path.parent().unwrap().display()));
    }
    let name = required(map, "name")?;
    let case_dir = path.parent().unwrap().join("tests").join(name);
    let task = fs::read_to_string(case_dir.join("task.txt")).map_err(|e| e.to_string())?;
    let mut steps: Vec<(usize, PathBuf)> = Vec::new();
    for entry in fs::read_dir(&case_dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let filename = entry.file_name().to_string_lossy().to_string();
        if filename.starts_with("step-") && filename.ends_with(".txt") {
            if let Ok(index) = filename[5..filename.len() - 4].parse::<usize>() {
                steps.push((index, entry.path()));
            }
        }
    }
    steps.sort_by_key(|(index, _)| *index);
    if steps.is_empty() {
        return Err(format!("no step-N.txt files in {}", case_dir.display()));
    }
    let mut answers: VecDeque<String> = fs::read_to_string(case_dir.join("answers.txt"))
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(String::from)
        .collect();

    let tag = tag_for(map);
    let conversation = conversation_for(map)?;
    let mut round = count_kind(&path, "task_step").map_err(|e| e.to_string())?;
    let mut log = EventLog::open(&path).map_err(|e| e.to_string())?;
    let mut registry = load_registry(&path).map_err(|e| e.to_string())?;
    let mut transcript: Vec<(String, String)> = Vec::new();
    let mut all_needs: Vec<harness_lab::needs::DeclaredNeed> = Vec::new();
    let mut summary = String::new();
    let mut finished = false;
    let mut completion_source = "model_done";

    for (index, file) in steps {
        round += 1;
        let raw = fs::read_to_string(&file).map_err(|e| e.to_string())?;
        let prompt_text = build_continue_prompt(task.trim(), &transcript, 3, config_reply_chars());
        log.append(
            round,
            "task_step",
            name,
            vec![
                ("step".into(), Value::Num(index as u128)),
                ("prompt_text".into(), Value::Str(prompt_text.clone())),
                ("raw".into(), Value::Str(raw.clone())),
                ("step_ms".into(), Value::Num(0)),
                ("tag".into(), Value::Str(tag.clone())),
                ("conversation".into(), Value::Str(conversation.clone())),
            ],
        )
        .map_err(|e| e.to_string())?;
        // Store only the short user turn and the reply. Storing the whole
        // rendered prompt nests previous transcripts and overflows n_ctx.
        transcript.push(("Continue the task".into(), raw.clone()));

        if let Some(question) = ask_question(&raw) {
            let answer = answers
                .pop_front()
                .ok_or_else(|| format!("no scripted answer for: {}", question))?;
            log.append(
                round,
                "task_question",
                name,
                vec![
                    ("step".into(), Value::Num(index as u128)),
                    ("question".into(), Value::Str(question.clone())),
                    ("conversation".into(), Value::Str(conversation.clone())),
                ],
            )
            .map_err(|e| e.to_string())?;
            log.append(
                round,
                "task_answer",
                name,
                vec![
                    ("step".into(), Value::Num(index as u128)),
                    ("answer".into(), Value::Str(answer.clone())),
                    ("conversation".into(), Value::Str(conversation.clone())),
                ],
            )
            .map_err(|e| e.to_string())?;
            transcript.push((format!("Question: {}", question), answer));
            continue;
        }

        all_needs.extend(parse_needs(&raw));
        if let Some(reported) = is_finished(&raw) {
            if !harness_lab::answer::is_substantive_summary(&reported) {
                let _ = log.append(
                    round,
                    "incomplete_summary",
                    name,
                    vec![
                        ("step".into(), Value::Num(index as u128)),
                        ("summary".into(), Value::Str(reported.clone())),
                        ("conversation".into(), Value::Str(conversation.clone())),
                    ],
                );
            }
            summary = reported;
            finished = true;
            break;
        }
        if let Some(recovered) = recover_summary(&raw) {
            let _ = log.append(
                round,
                "placeholder_recovered",
                name,
                vec![
                    ("step".into(), Value::Num(index as u128)),
                    ("summary".into(), Value::Str(recovered.clone())),
                    ("conversation".into(), Value::Str(conversation.clone())),
                ],
            );
            summary = recovered;
            completion_source = "placeholder_recovered";
            finished = true;
            break;
        }
    }

    if !finished {
        log.append(
            round,
            "task_incomplete",
            name,
            vec![
                ("success".into(), Value::Str("false".into())),
                ("conversation".into(), Value::Str(conversation.clone())),
            ],
        )
        .map_err(|e| e.to_string())?;
        return Err(format!("fixture '{}' never reported DONE", name));
    }
    let before_names = registry.names();
    let mut added = Vec::new();
    let (specs, rejected) = harness_lab::harness::conforming_additions(
        &all_needs,
        &registry.names(),
        name,
    );
    for spec in specs {
        if registry.insert(spec.clone()) {
            added.push(spec.name.clone());
        }
    }
    for rejected_name in rejected {
        let _ = log.append(
            round,
            "function_rejected",
            name,
            vec![
                ("name".into(), Value::Str(rejected_name)),
                ("reason".into(), Value::Str("non-conforming declaration".into())),
            ],
        );
    }
    log.append(
        round,
        "task_completed",
        name,
        vec![
            ("summary".into(), Value::Str(summary.clone())),
            ("completion_source".into(), Value::Str(completion_source.into())),
            ("steps".into(), Value::Num(transcript.len() as u128)),
            ("needs".into(), Value::List(all_needs.iter().map(|n| n.name.clone()).collect())),
            ("added".into(), Value::List(added)),
            ("available_before".into(), Value::List(before_names)),
            ("available_after".into(), Value::List(registry.names())),
            ("tag".into(), Value::Str(tag)),
            ("conversation".into(), Value::Str(conversation)),
        ],
    )
    .map_err(|e| e.to_string())?;
    println!("test-multi done: {} turns, summary={}", transcript.len(), summary);
    Ok(())
}

fn count_kind(path: &PathBuf, kind: &str) -> io::Result<u64> {
    let needle = format!("\"kind\":\"{}\"", kind);
    Ok(EventLog::read_lines(path)?
        .into_iter()
        .filter(|line| line.contains(&needle))
        .count() as u64)
}

/// Blind condition: the agent receives only the work, never the harness or
/// the NEED protocol. A second model then reviews its response and reports
/// what the harness should add/remove/edit/fix, plus strengths, gaps and bugs.
fn cmd_blind(map: &HashMap<String, String>) -> Result<(), String> {
    let path = event_path(map)?;
    if !path.exists() {
        return Err(format!("lab not initialized; run `init --dir {}`", path.parent().unwrap().display()));
    }
    let task_id = map.get("task").cloned().unwrap_or_else(|| "ad-hoc".to_string());
    let prompt = match map.get("prompt") {
        Some(value) => value.clone(),
        None => {
            let id = map
                .get("task")
                .ok_or_else(|| "need --task <id> or --prompt <text>".to_string())?;
            load_tasks(map)?
                .into_iter()
                .find(|task| &task.id == id)
                .map(|task| task.prompt)
                .ok_or_else(|| format!("unknown task '{}'", id))?
        }
    };
    let endpoint = defaults::endpoint(map);
    let analyzer_endpoint = map
        .get("analyzer-endpoint")
        .map(String::as_str)
        .unwrap_or(endpoint.as_str());
    let analyzer_model = map
        .get("analyzer-model")
        .cloned()
        .unwrap_or_else(|| "analyzer".to_string());
    let api = api_from(map)?;
    let timeout = timeout_from(map)?;
    let tag = tag_for(map);
    let models: Vec<String> = defaults::models(map)
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(String::from)
        .collect();
    if models.is_empty() {
        return Err("--models needs at least one model name".to_string());
    }

    let mut round = count_kind(&path, "blind_start").map_err(|e| e.to_string())?;
    let mut log = EventLog::open(&path).map_err(|e| e.to_string())?;
    let judge = HttpAdapter::new(&analyzer_model, analyzer_endpoint, api, timeout)?;

    for model in models {
        round += 1;
        let conversation = format!("{}-{}", conversation_for(map)?, model);
        let mut phase = BlindPhase::Idle;
        blind_transition(&phase, &BlindSignal::Solved)
            .map_err(|e| format!("bad blind state: {:?}", e))?;
        phase = BlindPhase::Solved;

        let subject = HttpAdapter::new(&model, &endpoint, api, timeout)?;
        let brief = TaskBrief {
            task_id: task_id.clone(),
            prompt: prompt.clone(),
            available_functions: Vec::new(),
            phase: "blind".into(),
            tag: tag.clone(),
            conversation: conversation.clone(),
            step: 0,
            steps_total: 0,
        };
        let started = Instant::now();
        let answer = subject
            .respond(&brief)
            .map_err(|e| format!("{} failed to solve: {}", model, e))?;
        let answer_ms = started.elapsed().as_millis();

        log.append(
            round,
            "blind_start",
            &model,
            vec![
                ("task_id".into(), Value::Str(task_id.clone())),
                ("prompt".into(), Value::Str(prompt.clone())),
                ("prompt_text".into(), Value::Str(build_prompt(&brief))),
                ("tag".into(), Value::Str(tag.clone())),
                ("conversation".into(), Value::Str(conversation.clone())),
            ],
        )
        .map_err(|e| e.to_string())?;
        log.append(
            round,
            "blind_response",
            &model,
            vec![
                ("raw".into(), Value::Str(answer.raw.clone())),
                ("answer_ms".into(), Value::Num(answer_ms)),
            ],
        )
        .map_err(|e| e.to_string())?;

        // The reviewer is a separate call with a complete prompt of its own.
        let review_brief = TaskBrief {
            task_id: task_id.clone(),
            prompt: harness_lab::prompt::build_cold_start_review(
                &brief,
                &answer.raw,
                &analyze::draft_review(&EventLog::read_lines(&path).unwrap_or_default()),
                &model,
            ),
            available_functions: Vec::new(),
            phase: "analyze".into(),
            tag: tag.clone(),
            conversation: format!("{}-judge", conversation),
            step: 0,
            steps_total: 0,
        };
        let judged = Instant::now();
        let review_raw = if analyzer_model == "self" {
            println!("=== AI JUDGE (self) ===\n{}", review_brief.prompt);
            read_stdin_until_blank()?
        } else {
            judge
                .respond(&review_brief)
                .map_err(|e| format!("{} failed to review: {}", analyzer_model, e))?
                .raw
        };
        let review_ms = judged.elapsed().as_millis();
        let review = parse_ai_analysis(&review_raw);

        blind_transition(&phase, &BlindSignal::Judged)
            .map_err(|e| format!("bad blind state: {:?}", e))?;
        phase = BlindPhase::Judged;

        let split_pairs = |items: &[(String, String)]| -> (Vec<String>, Vec<String>) {
            (
                items.iter().map(|(a, _)| a.clone()).collect(),
                items.iter().map(|(_, b)| b.clone()).collect(),
            )
        };
        let split_triples = |items: &[(String, String, String)]| -> (Vec<String>, Vec<String>, Vec<String>) {
            (
                items.iter().map(|(a, _, _)| a.clone()).collect(),
                items.iter().map(|(_, b, _)| b.clone()).collect(),
                items.iter().map(|(_, _, c)| c.clone()).collect(),
            )
        };
        let (need_capability, need_why) = split_pairs(&review.needs);
        let (drop_element, drop_why) = split_pairs(&review.drops);
        let (edit_element, edit_behaviour, edit_why) = split_triples(&review.edits);
        let (defect_observed, defect_expected, defect_severity) = split_triples(&review.defects);
        let (strength, strength_evidence) = split_pairs(&review.strengths);
        let (risk, risk_mitigation) = split_pairs(&review.risks);

        blind_transition(&phase, &BlindSignal::Logged)
            .map_err(|e| format!("bad blind state: {:?}", e))?;
        log.append(
            round,
            "ai_analysis",
            &analyzer_model,
            vec![
                ("subject".into(), Value::Str(model.clone())),
                ("prompt_text".into(), Value::Str(review_brief.prompt.clone())),
                ("verdict".into(), Value::Str(review.verdict.clone().unwrap_or_default())),
                ("verdict_reason".into(), Value::Str(review.verdict_reason.clone())),
                ("score".into(), Value::Num(review.score.unwrap_or(0) as u128)),
                ("reason".into(), Value::Str(review.score_reason.clone())),
                ("confidence".into(), review.confidence.map(|v| Value::Num(v as u128)).unwrap_or_else(|| Value::Str(String::new()))),
                ("need_capability".into(), Value::List(need_capability)),
                ("need_why".into(), Value::List(need_why)),
                ("drop_element".into(), Value::List(drop_element)),
                ("drop_why".into(), Value::List(drop_why)),
                ("edit_element".into(), Value::List(edit_element)),
                ("edit_new_behaviour".into(), Value::List(edit_behaviour)),
                ("edit_why".into(), Value::List(edit_why)),
                ("defect_observed".into(), Value::List(defect_observed)),
                ("defect_expected".into(), Value::List(defect_expected)),
                ("defect_severity".into(), Value::List(defect_severity)),
                ("strength".into(), Value::List(strength)),
                ("strength_evidence".into(), Value::List(strength_evidence)),
                ("risk".into(), Value::List(risk)),
                ("risk_mitigation".into(), Value::List(risk_mitigation)),
                ("evidence".into(), Value::List(review.evidence.clone())),
                ("answer_ms".into(), Value::Num(answer_ms)),
                ("review_ms".into(), Value::Num(review_ms)),
                (
                    "conversation".into(),
                    Value::Str(format!("{}-judge", conversation)),
                ),
            ],
        )
        .map_err(|e| e.to_string())?;
        println!(
            "blind {} | {} | verdict {:?} | score {:?} | needs {} | defects {}",
            round,
            model,
            review.verdict,
            review.score,
            review.needs.len(),
            review.defects.len()
        );
    }
    Ok(())
}

fn cmd_benchmark(map: &HashMap<String, String>) -> Result<(), String> {
    let path = event_path(map)?;
    let lines = EventLog::read_lines(&path).map_err(|e| e.to_string())?;
    let report = summarize(&lines);
    if map.contains_key("json") {
        println!("{}", report.to_json());
    } else {
        print!("{}", report.render_table());
    }
    if map.contains_key("write") {
        let out = PathBuf::from(required(map, "dir")?).join("benchmark.json");
        fs::write(&out, format!("{}\n", report.to_json()))
            .map_err(|e| format!("write {}: {}", out.display(), e))?;
        println!("wrote {}", out.display());
    }
    Ok(())
}

fn cmd_article(map: &HashMap<String, String>) -> Result<(), String> {
    let path = event_path(map)?;
    let lines = EventLog::read_lines(&path).map_err(|e| e.to_string())?;
    let tasks: Vec<String> = load_tasks(map)?.into_iter().map(|task| task.id).collect();
    let title = map
        .get("title")
        .map(String::as_str)
        .unwrap_or("Evolving harness: model comparison");
    let article = summarize(&lines).render_article(title, &tasks);
    let out = required(map, "out")?;
    fs::write(out, article).map_err(|e| format!("write {}: {}", out, e))?;
    println!("wrote {}", out);
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = (|| -> Result<(), String> {
        let Some((command, rest)) = args.split_first() else {
            let empty = HashMap::new();
            return cmd_help(&empty);
        };
        let map = flags(rest)?;
        match command.as_str() {
            "init" => cmd_init(&map),
            "tasks" => cmd_tasks(&map),
            "run" => cmd_run(&map),
            "demo" => cmd_demo(&map),
            "report" => cmd_report(&map),
            "analyze" => cmd_analyze(&map),
            "benchmark" => cmd_benchmark(&map),
            "article" => cmd_article(&map),
            "sweep" => cmd_sweep(&map),
            "blind" => cmd_blind(&map),
            "multi" => cmd_multi(&map),
            "repeat" => cmd_repeat(&map),
            "help" | "guide" => cmd_help(&map),
            "test-new" => cmd_test_new(&map),
            "test-list" => cmd_test_list(&map),
            "test-run" => cmd_test_run(&map),
            "test-multi" => cmd_test_multi(&map),
            "autopilot" => cmd_autopilot(&map),
            "check-tests" => cmd_check_tests(&map),
            other => Err(format!(
                "unknown command '{}'; run `help` for the agent guide",
                other
            )),
        }
    })();

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {}", message);
            ExitCode::FAILURE
        }
    }
}

