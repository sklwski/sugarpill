# AGENTS.md

sugarpill is dreadfully simple on purpose. If a change makes it harder to read top to bottom, it is wrong.

## What simple means here

- One binary, one loop, one job at a time. No worker pools, channels, actors or background tasks.
- One file per outside thing: `git.rs`, `pi.rs`, `github.rs`, `state.rs`, and later `jira.rs` and `gitlab.rs`. Add a file only for a new outside thing.
- State is one JSON file. No database, cache or queue.
- Shell out to `git` and `pi`. Do not add a library for something a command already does.
- A `match` beats a trait. A plain `struct` beats a generic. A `for` loop beats a long iterator chain.
- No trait, generic or macro of our own until two real cases exist side by side in the code.
- Write the second case as plain code next to the first. Then look at what they share, and abstract only that.
  Example: write the Jira source next to `github.rs`. Only when both exist, ask what they have in common.
- Prompts are plain strings next to the code that sends them.
- A rule the daemon can check goes into Rust code, not into a prompt.

## Limits

- A limit is a named constant, like `MAX_RETRIES`.

## Errors

- Errors are `anyhow::Result` with `.context("...")`. A job catches its own error, logs it and records the ID. No custom error types.
- The daemon runs unattended, so the failure path is the normal path. Before you finish, check it: `pi` crashes, the network drops, the description is empty, the MR has no diff.

## One-way doors

- A two-way door is a change you can undo. A one-way door is one you cannot, because it leaves this machine or someone else comes to depend on it.
- Local code, tests and docs are two-way doors. Go through them without asking.
- Anything outward-facing is a one-way door: a push, a Jira comment, a GitLab note, the `state.json` format, a log line, or any name or format that a person or program reads.
- A change to what a one-way door does, or to its contract, needs a human decision. Ask first.
- Never read, print or commit `.env` or a token. A leaked token is a one-way door.

## Scope

- The files in `specs/` define what exists. The README lists them in build order. Build the first one first.
- A feature that is in neither spec does not get built. Change the spec first, then the code.
- A new dependency is an architectural change. Add it to the spec that needs it first.
- Touch only what the task needs.

## Checks

Install the tools once: `pipx install pre-commit` and `cargo install cargo-deny --locked`. Then run `pre-commit install`.
`cargo lint` is the quick clippy run while you work. Run `pre-commit run --all-files` before every commit. CI runs the same command.
Run `pre-commit run --all-files --hook-stage pre-push` before every push. It adds `cargo deny`.

- A new test must fail without your change. Give it the sugar pill first: run it on the base commit.
- A failing check is yours until proven otherwise. Never assume it was already broken.
- Never loosen or skip a check to make it pass. If a check looks wrong, say so and stop.
- Never add an `#[expect]`, or an entry in `lint-exceptions.toml`, without the owner's approval. Say which lint you need and why, then stop.

## Comments

- Do not write comments. Names, types and small functions say what the code does.
- One exception: a short comment for something a reader cannot see in the code and would be tempted to change.
  That is a hidden constraint, a workaround for a bug in another tool, or a line that looks wrong and must stay.
  Say why, in one sentence per line.

## Writing

- Simple Technical English: short sentences, one idea each.
- No time estimates.

## Commits

The form is the [seven rules](https://cbea.ms/git-commit/#seven-rules), no prefix, no trailer, a body of at most 4 lines, no list.
It is on you:

- The subject says what changed, in the imperative mood.
- Add a body only when the reason is not obvious from the diff. Then say why, in 2 to 4 lines.
- Do not list files, restate the diff or report test results. The diff and CI show those.
- Never push to `main`: the ruleset blocks it. Work on a branch named `feature/...` or `bugfix/...` and open a pull request.
- One idea per pull request. The title is the subject of its main commit. Add a body only when the reason is not obvious, and end it with `Closes #N` when it comes from an issue.
- One idea per commit. Fold a fix into the commit it fixes before you push. Do not stack catch-up commits.
- Before you change code you do not understand, read its history with `git log -S` and `git blame`. The message says why it is there.
