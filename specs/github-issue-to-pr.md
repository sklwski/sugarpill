# Local Software Factory — GitHub Issue to PR (Rust MVP)

## Goal
Build a lightweight, single-binary Rust daemon that polls GitHub Issues on a timer and spawns headless `pi` coding agent sessions inside isolated `git worktree` directories.

### Core Workflow
**GitHub Issue -> GitHub PR:** When an open issue was created by me and is assigned to me, create an isolated worktree, run `pi` to implement and verify the change, push a branch, and open a draft pull request that closes the issue.

The target repository decides how the work is done. `pi` reads the repository's `AGENTS.md` by itself, so sugarpill does not prescribe commit messages, tests or style.

The first target repository is sugarpill itself.

---

## Simplicity Constraints
- **No database:** Store processed issue numbers in `state.json` (`{ "github": [123] }`).
  - A number is recorded after every finished attempt, success or failure, so a failing issue does not run again on every tick.
  - To retry an issue, delete its number from `state.json`.
  - A crash while writing must not leave a corrupt `state.json`.
- **Sequential execution:** One polling loop, one job at a time. The next tick waits for the running job. Ticks missed during a long job do not fire in a burst afterwards.
- **CLI Integration (`pi -p --mode json`):** Spawn `pi` as a child process and read its JSONL `stdout` line by line to log progress (`tool_execution_start`, `turn_end`, `agent_end`, `agent_settled`).
  - The run is over when the process exits. `agent_end` does not mean that: Pi can still retry or compact after it.
  - The final response is the text of the last `message_end` event whose message has the role `assistant`.
  - A non-zero exit code, or `agent_settled` with `aborted: true`, is a failure.
  - `pi` is killed after `PI_TIMEOUT_SECS`, and on Ctrl+C. A timeout is a failure.
- **Only my issues:** Issue text becomes a prompt for `pi`, and anyone can open an issue on a public repository.
  - Ask GitHub for issues with `creator` and `assignee` set to `GITHUB_OWNER`. Check `user.login` of every result again in code. A mismatch is skipped and logged.
  - Read only the title and the body. Never read comments.
  - Skip pull requests. The issues endpoint lists them too.
  - Refuse to start when `GITHUB_OWNER` is empty, so an empty value never means everyone.
- **No secrets in the agent:** The daemon never passes the App key or a token to `pi`. It does not sandbox `pi`.
  - The only children that get a token are the `git` calls that talk to `origin`. They get it in `GIT_CONFIG_*` environment variables, not in their arguments.
  - Those `git` calls run with `-c credential.helper=` and `GIT_TERMINAL_PROMPT=0`, so a rejected token never falls back to your own credentials and never waits for a prompt.
- **No merging:** sugarpill never merges a pull request and never turns on auto-merge.
- **Minimal dependencies:** `tokio`, `reqwest` (with rustls), `serde`, `serde_json`, `dotenvy`, `anyhow`, `tracing`, `tracing-subscriber`.
  - `git`, `pi` and `openssl` must be on `PATH`. `openssl` signs the App token request.

---

## Configuration (`.env`)
```env
GITHUB_REPO=sklwski/sugarpill
# The only login whose issues are worked. The issue must be created by and assigned to it.
GITHUB_OWNER=sklwski
GITHUB_APP_ID=123456
GITHUB_APP_INSTALLATION_ID=12345678
GITHUB_APP_KEY_PATH=/absolute/path/to/app.pem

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
└── github.rs      # GitHub REST API: App token, read the repository, list issues, create a pull request
```

A later spec adds `jira.rs` and `gitlab.rs` next to `github.rs`. Nothing is shared between them until both exist.

sugarpill keeps its files in `~/.local/state/sugarpill/`: `state.json` and `worktrees/`. Nothing is written inside `REPO_LOCAL_PATH` except through `git worktree`.

---

## Exact Execution Steps

### 0. Startup
1. Load the config and `state.json`. A missing `state.json` means an empty state.
2. Refuse to start when `GITHUB_OWNER` is empty.
3. Read the base branch from GitHub: `default_branch` of `GET /repos/{GITHUB_REPO}`.

### App token
The daemon uses a GitHub App, not a personal access token. It mints a fresh installation token for each GitHub call, and for each `git` call that talks to `origin`, because a token lives one hour and a job can run longer.
1. Sign a JWT with RS256 using `openssl dgst -sha256 -sign {GITHUB_APP_KEY_PATH}`. The claims are `iss` = `GITHUB_APP_ID`, `iat` = now minus `JWT_BACKDATE_SECS` (60) and `exp` = now plus `JWT_LIFETIME_SECS` (540).
2. `POST /app/installations/{GITHUB_APP_INSTALLATION_ID}/access_tokens` with that JWT. Limit the token to the repository and to the permissions `contents: write`, `pull_requests: write` and `issues: read`.

### 1. Issue Polling Flow
1. List issues (`GET /repos/{GITHUB_REPO}/issues`) with `state=open`, `creator={GITHUB_OWNER}`, `assignee={GITHUB_OWNER}`, `sort=created`, `direction=asc` and `per_page=100`. Issues past the first page wait for a later tick.
2. For each issue, skip it when it has a `pull_request` field, when `user.login` is not `GITHUB_OWNER` (ignore case), or when its number is in `state.json.github`.
3. A missing body is an empty string. The body is Markdown, so it needs no conversion.
4. Name the branch by [Conventional Branch 1.1.0](https://conventionalbranch.org/):
   - The type is `bugfix/` when the issue has the label `bug`, and `feature/` otherwise.
   - The description is the number and the title, lowercased, with every run of other characters than `a-z` and `0-9` turned into one hyphen. It is cut to `MAX_BRANCH_DESCRIPTION_CHARS` (50), then any leading or trailing hyphen is removed.
   - Example: issue 42 "Add a login page!" becomes `feature/42-add-a-login-page`.
5. Run `git fetch origin` in `REPO_LOCAL_PATH`.
6. If the branch already exists locally or on `origin`, or the worktree path exists, log a warning, record the number, and skip. A rerun must not overwrite earlier work.
7. Create the worktree at `~/.local/state/sugarpill/worktrees/{number}` on the new branch, from `origin/{base branch}`.
8. Run `pi -p --mode json` in the worktree with the prompt:
   > "Implement GitHub issue #{number}: {title}
   >
   > {body}
   >
   > Follow this repository's AGENTS.md. Commit your work on the current branch. Do not push."
9. Verify at least one new commit exists ahead of `origin/{base branch}`.
10. Push the branch to `origin`.
11. Open a draft pull request (`POST /repos/{GITHUB_REPO}/pulls`):
    - `title`: the issue title.
    - `draft`: `true`, so you decide when it is ready for review.
    - `body`: pi's final response, then a blank line and `Closes #{number}`. GitHub links the issue to the pull request, so no comment on the issue is needed.
12. Record the number in `state.json` and remove the worktree. The branch is pushed, so nothing is lost.

**On failure** (pi fails or times out, no new commit, push or API error):
- Record the number in `state.json`.
- Keep the worktree, so I can look at what the agent did.
- Log the reason and the worktree path. Nothing is posted to GitHub.

---

## Deliverables
Generate `Cargo.toml`, `.env.example`, `README.md`, and the `src/*.rs` modules above. Ensure `cargo check` and `cargo clippy -- -D warnings` pass.
