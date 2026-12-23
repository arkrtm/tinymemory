# tinymemory

**English** | [日本語](README.ja.md)

Tiny, fast, local long-term memory for coding agents — one shared store for **Claude Code** and **Codex CLI**.

```
/remember   →   /clear   →   memories load automatically
```

- **One Rust binary (~1 MB), plain Markdown files.** No daemon, no database, no MCP server, no web app, no API keys, no embeddings.
- **Both agents, one store.** Claude Code and Codex read and write the same `~/.tinymemory` directory.
- **Recall is automatic.** A `SessionStart` hook injects your project's memory into every new session — including right after `/clear`. In Claude Code a one-line confirmation — `tinymemory: loaded 2 facts + 1 session (project: myapp)` — is shown so you can see it worked; in Codex a static `Loading tinymemory` status line is shown while the hook runs.
- **Human-owned data.** Every memory is a Markdown file with frontmatter. `cat` it, edit it, grep it, put it in git.
- **Japanese-friendly search.** Substring matching with no tokenizer, so short CJK words (「人事」「経費」) hit exactly.

## Why

Existing agent-memory tools are heavy: background workers, Node/Bun/Python runtime chains, vector databases, web viewers, dozens of MCP tools. Most install failures come from that machinery, not from the memory itself. tinymemory deliberately excludes all of it. The agent writes the summary (it has the context), the binary stores and retrieves files (it is fast at that), and nothing else runs.

## Install

```sh
cargo install tinymemory
tinymemory init          # sets up hooks + skills for Claude Code and Codex
```

`tinymemory init claude` / `tinymemory init codex` installs one side only. Check the result with `tinymemory doctor`.

Prebuilt binaries (no Rust toolchain needed) are attached to each [GitHub Release](https://github.com/arkrtm/tinymemory/releases): macOS (arm64 / x86_64), static Linux builds (x86_64 / arm64, musl — any glibc) and Windows (x86_64). With [mise](https://mise.jdx.dev):

```sh
mise use -g github:arkrtm/tinymemory
```

Claude Code users can install the skills/hooks as a plugin instead:

```
/plugin marketplace add arkrtm/tinymemory
/plugin install tinymemory@tinymemory
```

(The binary is still needed on PATH: `cargo install tinymemory`.)

> Note: plugin-installed skills are namespaced — use `/tinymemory:remember` and `/tinymemory:recall`. The `tinymemory init` route installs the short `/remember` / `/recall` names shown below.

**Codex, one-time steps after `init`:**
- Start `codex` and approve the tinymemory hook in the trust review (`/hooks`).
- Optional, to let the agent save without an approval prompt under the default sandbox, add to `~/.codex/config.toml`:
  ```toml
  [sandbox_workspace_write]
  writable_roots = ["/Users/you/.tinymemory"]
  ```

**Native Windows:**
- Claude Code runs the hook with Git Bash, so Git for Windows is the only requirement.
- Codex runs hook commands through the session shell (PowerShell), where the `sh -c` hook command cannot run. `tinymemory init codex` therefore also writes a `commandWindows` PowerShell command into `~/.codex/hooks.json`, which Codex uses on Windows only. If you installed the Codex hook before this existed, or through the plugin (whose hook has no override), either put `sh` on PATH (for example Git's `usr\bin`) or remove the tinymemory entry from `hooks.json` and re-run `tinymemory init codex`. `tinymemory doctor` reports a Codex hook that cannot run instead of `ok`.
- In `writable_roots`, write the path as a TOML string with escaped backslashes (`"C:\\Users\\you\\.tinymemory"`); `init` prints it that way.

## Use

| In the session | What happens |
|---|---|
| `/remember` (Codex: `$remember`) | The agent writes a structured session summary and saves it with `tinymemory save`. |
| `/clear` | Context resets — the SessionStart hook auto-injects your memories into the fresh session and (Claude Code) shows a `tinymemory: loaded …` confirmation. |
| `/clear` after `tinymemory next "…"` | The new session opens with that next step on top. Say "continue". |
| `/recall` (Codex: `$recall`) | Manual recall mid-session. |
| `/dream` (Codex: `$dream`) | The agent consolidates accumulated memory: merges overlapping facts, updates outdated decisions, prunes superseded entries, archives old sessions. |

The remember → clear → recall loop is two keystrokes: `/remember`, then `/clear`. Recall needs none.

**Dreaming.** Like Claude Code's native Auto Dream (which only consolidates Claude's own memory files), tinymemory's store benefits from periodic consolidation — but in tinymemory the agent does it in your session, where you can watch. `tinymemory dream` mechanically finds the candidates (superseded entries, sessions that fell off the recall index, facts older than 90 days); the dream skill has the agent verify each against the current code, merge/update/delete facts, and `archive` old sessions (a reversible move into an `archive/` subdirectory).

**Dreaming is automatic.** When consolidation debt accumulates (3+ superseded entries or 5+ unindexed sessions), the memory block injected at the next session start ends with a directive telling the agent to consolidate before other work — so dreaming happens at the start of the next session with zero user action, exactly when context is fresh. `/dream` also works manually anytime, and `save` prints a nudge when debt builds up. Once consolidated, the directive disappears.

### CLI

```
tinymemory save     [--title T] [--type session|fact|card] [--tags a,b] [--global] [--project P]   # body via stdin
tinymemory next     [<text>]           # next step for the session after /clear, per worktree (stdin without text)
tinymemory cards    [pass|fail <id>]   # review cards due today / record an answer
tinymemory recall   [--budget 6000] [--sessions 3]
tinymemory search   <query> [--limit 10] [--json]     # substring match, Japanese OK
tinymemory list / show <id> / delete <id> / archive <id>
tinymemory dream    # consolidation report (input for the /dream skill)
tinymemory init [claude|codex|all] / doctor
```

## How it stores things

```
~/.tinymemory/memories/
├── myrepo-1a2b3c4d/                  # per project (git root-commit identity:
│   ├── 20260729-153000-a1b2.md       #  worktrees, clones, and moved repos
│   └── 20260728-101500-77ff.md       #  share the same memory)
└── _global/                          # user-wide facts & preferences
```

Each memory is Markdown with frontmatter (`id`, `type: session|fact|card`, `title`, `tags`, `created`, `source`, plus opaque provenance pointers `session` / `transcript` when the CLI reveals them, `branch` on sessions, `due` / `step` on cards). Three kinds:

- **session** — what happened, decisions, current state, next steps (written by the agent at `/remember`)
- **fact** — durable knowledge: build commands, invariants, preferences (`--global` for user-wide)
- **card** — a question you got wrong and its answer. `tinymemory cards` asks again after 1, 3, 7, 21 and 60 days, then archives it. Cards never enter the recall block; a session start only mentions how many are due.

On a feature branch, recall leads with that branch's newest summary, so parallel worktrees don't bury each other.

**Updating a decision:** re-save a fact with the same title — recall shows only the newest entry per title, and `save` prints `Supersedes <id>` so the agent can `tinymemory delete` the obsolete one. Everything is dated and ordered newest-first, so newer decisions always appear above older ones.

`recall` assembles a budget-limited block: all facts, the 3 most recent session summaries, then a one-line index of older sessions — the agent can `tinymemory search` / `tinymemory show <id>` for anything deeper.

**Provenance.** A summary is lossy by design — exact commands, exact error text, and verbatim requests stay in the CLI's own session transcript. So every save records *which session produced the memory*, when the CLI reveals it: the session id and transcript path the CLIs already expose (Claude Code via the environment and the SessionStart hook, Codex via the hook alone), stored as opaque frontmatter pointers and nothing more. `tinymemory show <id>` turns them into an Origin footer with a ready-to-run resume command (`claude --resume <id>` / `codex resume <id>`) and whether the transcript is still on disk — an agent that needs the exact string can go back to the raw log instead of guessing. The Claude Code link is exact; the Codex link is a best-effort guess (the most recently started session in the project), so concurrent same-project sessions — worktrees share a project — can occasionally stamp a sibling session. The binary never opens or parses a transcript; a dangling pointer just means the CLI cleaned it up. Claude Code does that after 30 days by default — `tinymemory doctor` warns about it; raise `cleanupPeriodDays` in `~/.claude/settings.json` to keep raw history longer. (The pointer plumbing lives in tiny `state/sessions/*.json` files inside `~/.tinymemory`, pruned after 7 days — working state, not memories.)

## Design constraints (what this tool will not do)

- No background processes, ports, or state outside `~/.tinymemory`
- No LLM API calls — summaries are written by the agent inside your session
- No transcript parsing — both CLIs mark their session files as internal formats. Memories may *point at* a transcript (an id and a path recorded at save time), but the binary never opens one
- No vector search — at memory scale (thousands of entries), scored substring scan over Markdown is single-digit milliseconds and beats trigram indexes for short Japanese words

Claude Code's auto-memory and Codex's native memories are per-tool. tinymemory's niche is the **shared, transparent** store: one set of files both agents read and write, which you can inspect and edit.

## License

MIT
