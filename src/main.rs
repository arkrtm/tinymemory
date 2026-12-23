mod cards;
mod dream;
mod hooks;
mod install;
mod memory;
mod next;
mod project;
mod recall;
mod search;
mod session;
mod store;

use std::io::{IsTerminal, Read};

use anyhow::{bail, Context, Result};
use lexopt::prelude::*;

use memory::{Memory, MemoryType};

const HELP: &str = "\
tinymemory — tiny, fast, local long-term memory for coding agents

USAGE:
    tinymemory <command> [options]

COMMANDS:
    save      Save a memory (body from stdin or --message)
                --title <T>       one-line title (default: first line of body);
                                  the question for a card
                --type <T>        session | fact | card   [default: session]
                --tags <a,b>      comma-separated tags
                --project <P>     override project identity
                --global          save to the user-wide global store
                --message <M>     body as an argument instead of stdin
    next      Leave the next step for the session after /clear (in this worktree)
                <text...>         or on stdin (quoted heredoc: the shell expands nothing)
    cards     Print the review cards due today, or record an answer
                pass <id> | fail <id>
    recall    Print the memory context block for the current project
                --budget <N>      max size in characters   [default: 6000]
                --sessions <N>    recent session bodies    [default: 3]
                --project <P>
    search    Search memories (substring match, Japanese OK)
                <query...>  --limit <N=10>  --project <P>  --global  --json
    list      List memories for the current project (+ global)
                --project <P>  --global  --json
    show      Print a memory file by id (+ an Origin provenance footer when known)
    delete    Delete a memory by id
    archive   Move a memory into the project's archive/ dir (out of recall/search; reversible)
    dream     Print a consolidation report: superseded entries, unindexed old
              sessions, aging facts — input for the dream skill
                --project <P>
    hook      Hook entry point (reads hook JSON on stdin): hook session-start
    init      Install hooks + skills: init [claude|codex|all]
    doctor    Check installation and project identity

    -h, --help        Show this help
    -V, --version     Show version

Store: ~/.tinymemory (override with TINYMEMORY_HOME)
";

fn main() {
    match run() {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("tinymemory: {e:#}");
            std::process::exit(1);
        }
    }
}

fn run() -> Result<i32> {
    let mut parser = lexopt::Parser::from_env();
    let cmd = match parser.next()? {
        None => {
            print!("{HELP}");
            return Ok(0);
        }
        Some(Short('h')) | Some(Long("help")) => {
            print!("{HELP}");
            return Ok(0);
        }
        Some(Short('V')) | Some(Long("version")) => {
            println!("tinymemory {}", env!("CARGO_PKG_VERSION"));
            return Ok(0);
        }
        Some(Value(v)) => v.string()?,
        Some(arg) => return Err(arg.unexpected().into()),
    };

    match cmd.as_str() {
        "save" => cmd_save(parser),
        "next" => cmd_next(parser),
        "cards" => cmd_cards(parser),
        "recall" => cmd_recall(parser),
        "search" => cmd_search(parser),
        "list" => cmd_list(parser),
        "show" => cmd_show(parser),
        "delete" => cmd_delete(parser),
        "archive" => cmd_archive(parser),
        "dream" => cmd_dream(parser),
        "hook" => cmd_hook(parser),
        "init" => cmd_init(parser),
        "doctor" => {
            drain(parser)?;
            install::doctor()?;
            Ok(0)
        }
        other => bail!("unknown command '{other}' (see --help)"),
    }
}

fn drain(mut parser: lexopt::Parser) -> Result<()> {
    match parser.next()? {
        None => Ok(()),
        Some(Short('h')) | Some(Long("help")) => {
            print!("{HELP}");
            std::process::exit(0);
        }
        Some(arg) => Err(arg.unexpected().into()),
    }
}

/// Resolve the target project from --global / --project / cwd.
fn resolve_project(global: bool, project_opt: Option<&str>) -> Result<project::Project> {
    if global {
        return Ok(project::global());
    }
    // A degenerate override (empty string, symbols only — e.g. an unset shell
    // variable) would silently collapse into a shared catch-all slug. Reject it
    // here so project::resolve stays infallible for the hook path.
    if let Some(name) = project_opt {
        if !name.chars().any(|c| c.is_alphanumeric() || c == '_') {
            bail!("--project must contain at least one alphanumeric character (got '{name}')");
        }
    }
    let cwd = std::env::current_dir().context("cannot determine current directory")?;
    Ok(project::resolve(&cwd, project_opt))
}

fn normalize_title(s: &str) -> String {
    memory::truncate_chars(&one_line(s), 120).to_string()
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Everything on stdin; an error on a terminal, where it would just hang.
fn read_piped(hint: &str) -> Result<String> {
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        bail!("{hint}");
    }
    let mut buf = String::new();
    stdin
        .lock()
        .read_to_string(&mut buf)
        .context("reading stdin")?;
    Ok(buf)
}

fn sniff_source() -> Option<String> {
    if std::env::var_os("CLAUDECODE").is_some() {
        return Some("claude-code".to_string());
    }
    if std::env::vars_os().any(|(k, _)| k.to_string_lossy().starts_with("CODEX_")) {
        return Some("codex".to_string());
    }
    None
}

fn cmd_save(mut parser: lexopt::Parser) -> Result<i32> {
    let mut title: Option<String> = None;
    let mut mtype = MemoryType::Session;
    let mut tags: Vec<String> = Vec::new();
    let mut global = false;
    let mut project_opt: Option<String> = None;
    let mut message: Option<String> = None;

    while let Some(arg) = parser.next()? {
        match arg {
            Long("title") => title = Some(parser.value()?.string()?),
            Long("type") => {
                let v = parser.value()?.string()?;
                mtype = MemoryType::parse(&v)
                    .with_context(|| format!("invalid --type '{v}' (session | fact | card)"))?;
            }
            Long("tags") => {
                tags = parser
                    .value()?
                    .string()?
                    .split(',')
                    .map(|t| t.trim().to_string())
                    .filter(|t| !t.is_empty())
                    .collect();
            }
            Long("global") => global = true,
            Long("project") => project_opt = Some(parser.value()?.string()?),
            Long("message") | Short('m') => message = Some(parser.value()?.string()?),
            Short('h') | Long("help") => {
                print!("{HELP}");
                return Ok(0);
            }
            arg => return Err(arg.unexpected().into()),
        }
    }

    let body = match message {
        Some(m) => m,
        None => read_piped("no input: pipe the body on stdin or pass --message")?,
    };
    if body.trim().is_empty() {
        bail!("empty memory body — nothing saved");
    }
    // A question must survive whole, and the answer is no substitute for it.
    let title = title
        .map(|t| match mtype {
            MemoryType::Card => one_line(&t),
            _ => normalize_title(&t),
        })
        .filter(|t| !t.is_empty());
    if mtype == MemoryType::Card && title.is_none() {
        bail!("a card needs its question: --title \"<question>\"");
    }

    let proj = resolve_project(global, project_opt.as_deref())?;
    let source = sniff_source();
    // Provenance lookup keys on the project of the *cwd* (what the hook
    // recorded), not on where the memory is filed — a --global or --project
    // save still originates from the session running here.
    let link = {
        let cwd_slug = if !global && project_opt.is_none() {
            Some(proj.slug.clone())
        } else {
            std::env::current_dir()
                .ok()
                .map(|cwd| project::resolve(&cwd, None).slug)
        };
        session::resolve(source.as_deref(), cwd_slug.as_deref())
    };
    let now = jiff::Zoned::now();
    // The worktree this save belongs to: none for a save filed elsewhere, and
    // none when the directory is gone (the body must still be saved).
    let here = std::env::current_dir()
        .ok()
        .filter(|_| mtype == MemoryType::Session && !global && project_opt.is_none());
    let mut mem = Memory {
        id: String::new(),
        mtype,
        title: title.unwrap_or_else(|| memory::derive_title(&body)),
        project: (proj.slug != store::GLOBAL_SLUG).then(|| proj.name.clone()),
        tags,
        created: now.timestamp(),
        // Microsecond precision: successive saves in the same second (the
        // normal agent flow) must still order deterministically, or the
        // newest-wins dedup in recall could pick the older entry.
        created_raw: now.strftime("%Y-%m-%dT%H:%M:%S%.6f%:z").to_string(),
        source,
        session: link.session,
        transcript: link.transcript,
        branch: here.as_deref().and_then(project::branch),
        due: None,
        step: 0,
        body,
        path: None,
    };

    if mtype == MemoryType::Card {
        cards::schedule(&mut mem);
    }

    match store::save(&mut mem, &proj.slug)? {
        store::SaveOutcome::Saved {
            id,
            path,
            superseded,
            debt,
        } => {
            // A newer summary makes an earlier next step obsolete.
            let dropped_next = here.as_deref().is_some_and(next::clear);
            println!(
                "Saved {id} ({}, project: {}) → {}",
                mem.mtype.as_str(),
                proj.name,
                path.display()
            );
            if dropped_next {
                println!("Dropped the earlier `tinymemory next` step — leave a new one if it still applies.");
            }
            if mtype == MemoryType::Card {
                // One question, one card: the old answer must not be asked too.
                for old in &superseded {
                    store::archive(old)?;
                    println!("Replaces {old} (same question — archived)");
                }
            } else if !superseded.is_empty() {
                println!(
                    "Supersedes {} (same title — older entry hidden from recall; `tinymemory delete <id>` if obsolete)",
                    superseded.join(", ")
                );
            }
            if debt.is_due() {
                println!(
                    "Note: consolidation debt has accumulated ({} superseded, {} unindexed sessions) — run the dream skill in a fresh session to tidy the store.",
                    debt.superseded, debt.beyond_index
                );
            }
        }
        store::SaveOutcome::Duplicate { id } => {
            println!("Duplicate of {id} — not saved.");
        }
    }
    Ok(0)
}

fn cmd_next(mut parser: lexopt::Parser) -> Result<i32> {
    let mut words: Vec<String> = Vec::new();
    while let Some(arg) = parser.next()? {
        match arg {
            Value(v) => words.push(v.string()?),
            Short('h') | Long("help") => {
                print!("{HELP}");
                return Ok(0);
            }
            arg => return Err(arg.unexpected().into()),
        }
    }
    let text = if words.is_empty() {
        read_piped("next needs the instruction for the next session (as text or on stdin)")?
    } else {
        words.join(" ")
    };
    if text.trim().is_empty() {
        bail!("next needs the instruction for the next session");
    }
    let cwd = std::env::current_dir().context("cannot determine current directory")?;
    next::set(&cwd, &text)?;
    println!(
        "Next step saved — it opens the next session here. Run /clear (Pi: /new), then say \"continue\"."
    );
    Ok(0)
}

fn cmd_cards(mut parser: lexopt::Parser) -> Result<i32> {
    let mut args: Vec<String> = Vec::new();
    while let Some(arg) = parser.next()? {
        match arg {
            Value(v) => args.push(v.string()?),
            Short('h') | Long("help") => {
                print!("{HELP}");
                return Ok(0);
            }
            arg => return Err(arg.unexpected().into()),
        }
    }
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {
            let due = cards::due()?;
            if due.is_empty() {
                println!("No cards due.");
            }
            for c in &due {
                let from = c.project.as_deref().unwrap_or("global");
                println!(
                    "## {} ({}, project: {from})\n{}\n",
                    c.title,
                    c.id,
                    c.body.trim_end()
                );
            }
            if !due.is_empty() {
                println!(
                    "Agent: ask one question at a time without showing the answer, then record it: \
                     `tinymemory cards pass <id>` or `tinymemory cards fail <id>`."
                );
            }
        }
        ["pass", id] => println!("{}", cards::answer(id, true)?),
        ["fail", id] => println!("{}", cards::answer(id, false)?),
        _ => bail!("usage: tinymemory cards [pass <id> | fail <id>]"),
    }
    Ok(0)
}

fn cmd_recall(mut parser: lexopt::Parser) -> Result<i32> {
    let mut budget = recall::DEFAULT_BUDGET;
    let mut sessions = recall::DEFAULT_SESSIONS;
    let mut project_opt: Option<String> = None;

    while let Some(arg) = parser.next()? {
        match arg {
            Long("budget") => budget = parser.value()?.parse()?,
            Long("sessions") => sessions = parser.value()?.parse()?,
            Long("project") => project_opt = Some(parser.value()?.string()?),
            Short('h') | Long("help") => {
                print!("{HELP}");
                return Ok(0);
            }
            arg => return Err(arg.unexpected().into()),
        }
    }

    let proj = resolve_project(false, project_opt.as_deref())?;
    let mems = store::load_project_and_global(&proj.slug)?;
    // Another project's sessions say nothing about the branch checked out here.
    let branch = std::env::current_dir()
        .ok()
        .filter(|_| project_opt.is_none())
        .and_then(|d| project::topic_branch(&d));
    if let Some(recall) = recall::assemble(&proj.name, &mems, budget, sessions, branch.as_deref()) {
        print!("{}", recall.text);
    }
    Ok(0)
}

fn cmd_search(mut parser: lexopt::Parser) -> Result<i32> {
    let mut terms: Vec<String> = Vec::new();
    let mut limit = 10usize;
    let mut global = false;
    let mut project_opt: Option<String> = None;
    let mut json = false;

    while let Some(arg) = parser.next()? {
        match arg {
            Value(v) => terms.push(v.string()?),
            Long("limit") => limit = parser.value()?.parse()?,
            Long("global") => global = true,
            Long("project") => project_opt = Some(parser.value()?.string()?),
            Long("json") => json = true,
            Short('h') | Long("help") => {
                print!("{HELP}");
                return Ok(0);
            }
            arg => return Err(arg.unexpected().into()),
        }
    }
    if terms.is_empty() {
        bail!("search needs a query");
    }

    let proj = resolve_project(global, project_opt.as_deref())?;
    let mems = if global {
        store::load_slug(store::GLOBAL_SLUG)?
    } else {
        store::load_project_and_global(&proj.slug)?
    };
    let hits = search::search(&mems, &terms.join(" "), jiff::Timestamp::now(), limit);

    if json {
        println!("{}", serde_json::to_string_pretty(&search::to_json(&hits))?);
    } else if hits.is_empty() {
        println!("No matches.");
    } else {
        for h in &hits {
            println!(
                "{:>6.2}  [{}] {} ({}, {})",
                h.score,
                h.memory.date(),
                h.memory.title,
                h.memory.id,
                h.memory.mtype.as_str()
            );
            if !h.snippet.is_empty() {
                println!("        {}", h.snippet);
            }
        }
    }
    Ok(0)
}

fn cmd_list(mut parser: lexopt::Parser) -> Result<i32> {
    let mut global = false;
    let mut project_opt: Option<String> = None;
    let mut json = false;

    while let Some(arg) = parser.next()? {
        match arg {
            Long("global") => global = true,
            Long("project") => project_opt = Some(parser.value()?.string()?),
            Long("json") => json = true,
            Short('h') | Long("help") => {
                print!("{HELP}");
                return Ok(0);
            }
            arg => return Err(arg.unexpected().into()),
        }
    }

    let proj = resolve_project(global, project_opt.as_deref())?;
    let mut mems = if global {
        store::load_slug(store::GLOBAL_SLUG)?
    } else {
        store::load_project_and_global(&proj.slug)?
    };
    mems.sort_by(|a, b| b.created.cmp(&a.created));

    if json {
        let arr: Vec<serde_json::Value> = mems
            .iter()
            .map(|m| {
                serde_json::json!({
                    "id": m.id,
                    "type": m.mtype.as_str(),
                    "title": m.title,
                    "date": m.date(),
                    "tags": m.tags,
                    "project": m.project,
                    "path": m.path.as_ref().map(|p| p.display().to_string()),
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&arr)?);
    } else if mems.is_empty() {
        println!("No memories for project '{}'.", proj.name);
    } else {
        for m in &mems {
            println!(
                "{}  {:<7}  {}  {}",
                m.id,
                m.mtype.as_str(),
                m.date(),
                m.title
            );
        }
    }
    Ok(0)
}

fn positional(mut parser: lexopt::Parser, what: &str) -> Result<String> {
    let mut value: Option<String> = None;
    while let Some(arg) = parser.next()? {
        match arg {
            Value(v) if value.is_none() => value = Some(v.string()?),
            Short('h') | Long("help") => {
                print!("{HELP}");
                std::process::exit(0);
            }
            arg => return Err(arg.unexpected().into()),
        }
    }
    value.with_context(|| format!("missing {what}"))
}

fn cmd_show(parser: lexopt::Parser) -> Result<i32> {
    let id = positional(parser, "memory id")?;
    match store::find_by_id(&id)? {
        Some(mem) => {
            let path = mem.path.as_ref().expect("loaded memory has a path");
            let text = std::fs::read_to_string(path)?;
            print!("{text}");
            print_origin(&mem, text.ends_with('\n'));
            Ok(0)
        }
        None => bail!("no memory with id '{id}'"),
    }
}

/// Provenance footer for `show`: turns the opaque frontmatter pointers into a
/// ready-to-run resume command and a liveness note. Display only — the
/// transcript file itself is never opened. Without provenance nothing is
/// printed at all, keeping `show` a byte-identical file dump.
fn print_origin(mem: &Memory, file_ended_with_newline: bool) {
    if mem.session.is_none() && mem.transcript.is_none() {
        return;
    }
    // Frontmatter values may come from a hand-edited file: never let control
    // characters through to the terminal.
    let clean = |s: &str| -> String {
        s.chars()
            .map(|c| if c.is_control() { '?' } else { c })
            .collect()
    };
    if !file_ended_with_newline {
        println!();
    }
    println!("\n---");
    if let Some(sid) = &mem.session {
        // A resume argument must never smuggle flags or paths into the
        // user's shell; ids that fail validation are shown without one.
        match (mem.source.as_deref(), session::safe_id(sid)) {
            (Some("claude-code"), Some(sid)) => {
                println!("Origin: claude-code session {sid} — resume: claude --resume {sid}");
            }
            (Some("codex"), Some(sid)) => {
                println!("Origin: codex session {sid} — resume: codex resume {sid}");
            }
            _ => println!("Origin: session {}", clean(sid)),
        }
    }
    if let Some(t) = &mem.transcript {
        let status = if std::path::Path::new(t).is_file() {
            "on disk — the raw session log, greppable for exact commands and errors"
        } else {
            "no longer on disk — rely on the summary"
        };
        println!("Transcript: {} ({status})", clean(t));
    }
}

fn cmd_delete(parser: lexopt::Parser) -> Result<i32> {
    let id = positional(parser, "memory id")?;
    match store::delete(&id)? {
        Some(path) => {
            println!("Deleted {}", path.display());
            Ok(0)
        }
        None => bail!("no memory with id '{id}'"),
    }
}

fn cmd_archive(parser: lexopt::Parser) -> Result<i32> {
    let id = positional(parser, "memory id")?;
    match store::archive(&id)? {
        Some(dest) => {
            println!("Archived {id} → {}", dest.display());
            println!("(out of recall/search; restore by moving the file up one directory)");
            Ok(0)
        }
        None => bail!("no memory with id '{id}'"),
    }
}

fn cmd_dream(mut parser: lexopt::Parser) -> Result<i32> {
    let mut project_opt: Option<String> = None;
    while let Some(arg) = parser.next()? {
        match arg {
            Long("project") => project_opt = Some(parser.value()?.string()?),
            Short('h') | Long("help") => {
                print!("{HELP}");
                return Ok(0);
            }
            arg => return Err(arg.unexpected().into()),
        }
    }
    let proj = resolve_project(false, project_opt.as_deref())?;
    let mems = store::load_project_and_global(&proj.slug)?;
    print!(
        "{}",
        dream::report(&proj.name, &mems, jiff::Timestamp::now())
    );
    Ok(0)
}

fn cmd_hook(parser: lexopt::Parser) -> Result<i32> {
    // Hook contract: never fail, never print errors to stdout.
    let event = match positional(parser, "hook event") {
        Ok(e) => e,
        Err(_) => return Ok(0),
    };
    match event.as_str() {
        "session-start" => hooks::session_start(),
        other => {
            // Unknown/future events: stay silent so a newer plugin with an
            // older binary degrades gracefully.
            eprintln!("tinymemory: ignoring unknown hook event '{other}'");
        }
    }
    Ok(0)
}

fn cmd_init(mut parser: lexopt::Parser) -> Result<i32> {
    let mut which = "all".to_string();
    while let Some(arg) = parser.next()? {
        match arg {
            Value(v) => which = v.string()?,
            Long("yes") | Short('y') => {} // accepted for forward compatibility
            Short('h') | Long("help") => {
                print!("{HELP}");
                return Ok(0);
            }
            arg => return Err(arg.unexpected().into()),
        }
    }
    install::init(&which)?;
    Ok(0)
}
