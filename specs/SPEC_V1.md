# Local Software Factory — v1 Specification (Rust MVP)

## Goal
Build a lightweight, single-binary Rust daemon that polls Jira on a timer and spawns headless `pi` coding agent sessions inside isolated `git worktree` directories.

### Core Workflow
**Jira Ticket -> GitLab MR:** When a Jira issue matches my query and is assigned to me, create an isolated worktree, run `pi` to implement and verify the change, push a branch, open a draft GitLab Merge Request, and comment the MR link on Jira.

The target repository decides how the work is done. `pi` reads the repository's `AGENTS.md` by itself, so sugarpill does not prescribe commit messages, tests or style.

---

## Simplicity Constraints (v1)
- **No database:** Store processed Jira keys in `state.json` (`{ "jira": ["PROJ-123"] }`).
  - A key is recorded after every finished attempt, success or failure, so a failing ticket does not run again on every tick.
  - To retry a ticket, delete its key from `state.json`.
  - A crash while writing must not leave a corrupt `state.json`.
- **Sequential execution:** One polling loop, one job at a time. The next tick waits for the running job. Ticks missed during a long job do not fire in a burst afterwards.
- **CLI Integration (`pi -p --mode json`):** Spawn `pi` as a child process and read its JSONL `stdout` line by line to log progress (`tool_execution_start`, `turn_end`, `agent_end`, `agent_settled`).
  - The run is over when the process exits. `agent_end` does not mean that: Pi can still retry or compact after it.
  - The final response is the text of the last `message_end` event whose message has the role `assistant`.
  - A non-zero exit code, or `agent_settled` with `aborted: true`, is a failure.
  - `pi` is killed after `PI_TIMEOUT_SECS`, and on Ctrl+C. A timeout is a failure.
- **No secrets in the agent:** `JIRA_API_TOKEN` and `GITLAB_TOKEN` never reach a child process, `git` or `pi`. The agent needs neither: the daemon pushes and calls the APIs.
- **Minimal dependencies:** `tokio`, `reqwest` (with rustls), `serde`, `serde_json`, `dotenvy`, `anyhow`, `tracing`, `tracing-subscriber`.

---

## Configuration (`.env`)
```env
JIRA_BASE_URL=https://your-site.atlassian.net
JIRA_EMAIL=you@example.com
JIRA_API_TOKEN=your_jira_token
# Which tickets to work. sugarpill adds the rest, see "Jira Polling Flow".
JIRA_JQL=project = PROJ AND labels = sugarpill

GITLAB_BASE_URL=https://gitlab.com
GITLAB_TOKEN=your_gitlab_pat
GITLAB_PROJECT_ID=12345678

REPO_LOCAL_PATH=/absolute/path/to/local/repo
POLL_INTERVAL_SECS=60
PI_TIMEOUT_SECS=3600
```

---

## Architecture & Module Layout
Keep the crate small and flat:
```text
src/
├── main.rs        # Config loading, polling loop, Ctrl+C shutdown
├── state.rs       # Read and write state.json
├── git.rs         # git fetch, git worktree add/remove, git push
├── pi.rs          # Spawns `pi -p --mode json`, logs progress, extracts the final response
├── jira.rs        # Jira REST API v3: search with JQL, add a comment
└── gitlab.rs      # GitLab REST API v4: read the project, create a merge request
```

sugarpill keeps its files in `~/.local/state/sugarpill/`: `state.json` and `worktrees/`. Nothing is written inside `REPO_LOCAL_PATH` except through `git worktree`.

---

## Exact Execution Steps

### 0. Startup
1. Load the config and `state.json`. A missing `state.json` means an empty state.
2. Refuse to start when `JIRA_JQL` contains `ORDER BY`, because sugarpill wraps it in a larger query.
3. Read the base branch from GitLab: `default_branch` of `GET /api/v4/projects/{GITLAB_PROJECT_ID}`.

### 1. Jira Polling Flow
1. Search Jira (`GET {JIRA_BASE_URL}/rest/api/3/search/jql`) for the fields `summary`, `description` and `issuetype`, with:
   `({JIRA_JQL}) AND assignee = currentUser() AND statusCategory != Done ORDER BY created ASC`
   The daemon adds the assignee and status rules itself, so a broad `JIRA_JQL` cannot pick up someone else's ticket or a finished one.
2. For each issue, check if `issue.key` exists in `state.json.jira`. If yes, skip.
3. Convert `fields.description` to plain text. In API v3 it is an Atlassian Document Format (ADF) tree, not a string. A missing description is an empty string.
4. Name the branch by [Conventional Branch 1.1.0](https://conventionalbranch.org/):
   - The type is `bugfix/` when the issue type is `Bug`, and `feature/` otherwise.
   - The description is the lowercased key and summary, with every run of other characters than `a-z` and `0-9` turned into one hyphen. It is cut to `MAX_BRANCH_DESCRIPTION_CHARS` (50), then any leading or trailing hyphen is removed.
   - Example: `PROJ-123` "Add a login page!" becomes `feature/proj-123-add-a-login-page`.
5. Run `git fetch origin` in `REPO_LOCAL_PATH`.
6. If the branch already exists locally or on `origin`, or the worktree path exists, log a warning, record `{KEY}`, and skip. A rerun must not overwrite earlier work.
7. Create the worktree at `~/.local/state/sugarpill/worktrees/{KEY}` on the new branch, from `origin/{base branch}`.
8. Run `pi -p --mode json` in the worktree with the prompt:
   > "Implement Jira issue {KEY}: {Summary}
   >
   > {Description}
   >
   > Follow this repository's AGENTS.md. Commit your work on the current branch. Do not push."
9. Verify at least one new commit exists ahead of `origin/{base branch}`.
10. Push the branch to `origin`.
11. Open a draft MR (`POST /api/v4/projects/{id}/merge_requests`):
    - `title`: `Draft: {Summary}`. The `Draft:` prefix makes it a draft, so you decide when it is ready for review.
    - `description`: pi's final response, then a link to `{JIRA_BASE_URL}/browse/{KEY}`.
12. Post the MR URL as a comment on the Jira issue (`POST /rest/api/3/issue/{KEY}/comment`). In API v3 the comment body must be ADF.
13. Record `{KEY}` in `state.json` and remove the worktree. The branch is pushed, so nothing is lost.

**On failure** (pi fails or times out, no new commit, push or API error):
- Record `{KEY}` in `state.json`.
- Keep the worktree, so I can look at what the agent did.
- Log the reason and the worktree path. Nothing is posted to Jira or GitLab.

---

## Deliverables
Generate `Cargo.toml`, `.env.example`, `README.md`, and the `src/*.rs` modules above. Ensure `cargo check` and `cargo clippy -- -D warnings` pass.
