# Local Software Factory — GitHub Issue to Verified PR

## Goal
Build a lightweight, single-binary Rust daemon that polls GitHub Issues on a timer and spawns `pi` coding agent sessions inside isolated `git worktree` directories.

### Core Workflow
**GitHub Issue -> verified GitHub PR:** When an open issue was created by me and is assigned to me, a blind tester writes acceptance tests from the issue alone, the daemon proves they fail on the base commit, a coder implements the issue until they pass, an independent reviewer checks the diff, and the daemon opens a draft pull request with the evidence.

The verification follows one principle from **Agensh**: *no agent grades its own work.* The tester has not seen the implementation. The coder has not seen the tests. The reviewer cannot change files. Rules the daemon can check are checked in Rust, not in a prompt.

The target repository decides how the work is done. `pi` reads the repository's `AGENTS.md` by itself, so sugarpill does not prescribe commit messages, code style or the tools of the repository.

The first target repository is sugarpill itself.

---

## Simplicity Constraints
- **No database:** Store processed issue numbers in `state.json` (`{ "github": [123] }`).
  - A number is recorded after every finished attempt, success or failure, so a failing issue does not run again on every tick.
  - To retry an issue, delete its number from `state.json`.
  - A crash while writing must not leave a corrupt `state.json`.
- **Sequential execution:** One polling loop, one job at a time. The next tick waits for the running job. Ticks missed during a long job do not fire in a burst afterwards.
- **Two ways to run `pi`:**
  - One-shot `pi -p --mode json` for the tester and the reviewer. Read its JSONL `stdout` line by line to log progress (`tool_execution_start`, `turn_end`, `agent_end`, `agent_settled`).
  - `pi --mode rpc` for the coder, so the daemon can steer one live session. See the RPC driver below.
- **Run is over at `agent_settled`, or when the process exits.** `agent_end` does not mean that: Pi can still retry or compact after it.
  - The final response is the text of the last `message_end` event whose message has the role `assistant`.
  - A non-zero exit code, or `agent_settled` with `aborted: true`, is a failure.
  - `pi` is killed after `PI_TIMEOUT_SECS` per prompt, and on Ctrl+C. A timeout is a failure.
- **Only my issues:** Issue text becomes a prompt for `pi`, and anyone can open an issue on a public repository.
  - Ask GitHub for issues with `creator` and `assignee` set to `GITHUB_OWNER`. Check `user.login` of every result again in code. A mismatch is skipped and logged.
  - Read only the title and the body. Never read comments.
  - Skip pull requests. The issues endpoint lists them too.
  - Refuse to start when `GITHUB_OWNER` is empty, so an empty value never means everyone.
- **No secrets in the agent:** The daemon never passes the App key or a token to `pi`. It does not sandbox `pi`.
  - The only children that get a token are the `git` calls that talk to `origin`. They get it in `GIT_CONFIG_*` environment variables, not in their arguments.
  - Those `git` calls run with `-c credential.helper=` and `GIT_TERMINAL_PROMPT=0`, so a rejected token never falls back to your own credentials and never waits for a prompt.
- **Bot identity:** The daemon sets `GIT_AUTHOR_NAME`, `GIT_AUTHOR_EMAIL`, `GIT_COMMITTER_NAME` and `GIT_COMMITTER_EMAIL` from `GIT_BOT_NAME` and `GIT_BOT_EMAIL` for every `pi` run and every commit it makes. A test checks that the commits of a run carry that identity.
- **Protected paths are CODEOWNERS:** The daemon keeps no list of protected paths. The target repository's CODEOWNERS and branch rules block them.
- **No merging:** sugarpill never merges a pull request and never turns on auto-merge.
- **Minimal dependencies:** `tokio`, `reqwest` (with rustls), `serde`, `serde_json`, `dotenvy`, `anyhow`, `tracing`, `tracing-subscriber`.
  - `git`, `pi`, `bash` and `openssl` must be on `PATH`. `openssl` signs the App token request.
  - Glob matching uses git pathspecs (`':(glob)<pattern>'`). Checksums use `git hash-object`.

---

## Configuration (`.env`)
```env
GITHUB_REPO=sklwski/sugarpill
# The only login whose issues are worked. The issue must be created by and assigned to it.
GITHUB_OWNER=sklwski
GITHUB_APP_ID=123456
GITHUB_APP_INSTALLATION_ID=12345678
GITHUB_APP_KEY_PATH=/absolute/path/to/app.pem
GIT_BOT_NAME=not-sklwski[bot]
GIT_BOT_EMAIL=374860197+not-sklwski[bot]@users.noreply.github.com

REPO_LOCAL_PATH=/absolute/path/to/local/repo
POLL_INTERVAL_SECS=60
PI_TIMEOUT_SECS=3600

LINT_CMD=cargo clippy -- -D warnings
TEST_CMD=cargo test
# {NUMBER} is replaced with the issue number. Runs only the blind acceptance tests.
ACCEPTANCE_TEST_CMD=cargo test --test acceptance_{NUMBER}
# The files the tester may create. The tester may change nothing else.
ACCEPTANCE_TEST_GLOB=tests/acceptance_{NUMBER}.*
MAX_CHANGED_FILES=50
MAX_RETRIES=3
MAX_LOG_LINES=200
```

`LINT_CMD`, `TEST_CMD` and `ACCEPTANCE_TEST_CMD` run with `bash -lc` in the worktree. They get no token from the daemon.

---

## Architecture & Module Layout
Keep the crate small and flat:
```text
src/
├── main.rs        # Config loading, polling loop, Ctrl+C shutdown
├── state.rs       # Read and write state.json
├── git.rs         # git fetch, worktree add/remove, diff, hash-object, push
├── pi.rs          # Spawns `pi -p --mode json`, logs progress, extracts the final response
├── pi_rpc.rs      # Drives `pi --mode rpc`: prompt, steer, abort
├── verify.rs      # Runs the commands, the guards, the evidence check, builds the report
└── github.rs      # GitHub REST API: App token, read the repository, list issues, create a pull request
```

A later spec adds `jira.rs` and `gitlab.rs` next to `github.rs`. Nothing is shared between them until both exist.

sugarpill keeps its files in `~/.local/state/sugarpill/`: `state.json`, `worktrees/` and `acceptance/{number}/`. Nothing is written inside `REPO_LOCAL_PATH` except through `git worktree`.

---

## Build Order
The deliverable is one. It is built in steps, and the daemon runs end to end after each step. No step is thrown away by a later one.
1. Issue to draft PR: poll, worktree, coder through `pi_rpc.rs` with no steering, push, draft PR.
2. Commands and the self-healing loop: `LINT_CMD`, `TEST_CMD`, the retry steering, the blast-radius guard, the report.
3. The blind tester, the base-commit gate and the tamper check.
4. The independent reviewer and the evidence check.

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

### 1. Issue polling
1. List issues (`GET /repos/{GITHUB_REPO}/issues`) with `state=open`, `creator={GITHUB_OWNER}`, `assignee={GITHUB_OWNER}`, `sort=created`, `direction=asc` and `per_page=100`. Issues past the first page wait for a later tick.
2. For each issue, skip it when it has a `pull_request` field, when `user.login` is not `GITHUB_OWNER` (ignore case), or when its number is in `state.json.github`.
3. A missing body is an empty string. The body is Markdown, so it needs no conversion.
4. Name the branch by [Conventional Branch 1.1.0](https://conventionalbranch.org/):
   - The type is `bugfix/` when the issue has the label `bug`, and `feature/` otherwise.
   - The description is the number and the title, lowercased, with every run of other characters than `a-z` and `0-9` turned into one hyphen. It is cut to `MAX_BRANCH_DESCRIPTION_CHARS` (50), then any leading or trailing hyphen is removed.
   - Example: issue 42 "Add a login page!" becomes `feature/42-add-a-login-page`.
5. Run `git fetch origin` in `REPO_LOCAL_PATH`.
6. If the branch already exists locally or on `origin`, or a worktree path exists, log a warning, record the number, and skip. A rerun must not overwrite earlier work.

### 2. The verification ladder (cheap first, costly last)
For every issue the daemon creates up to three worktrees off `origin/{base branch}`, one after the other:
- `worktrees/{number}-test`, detached, for the tester.
- `worktrees/{number}`, on the new branch, for the coder.
- `worktrees/{number}-review`, detached at the coder's last commit, for the reviewer.

The tester runs and is removed before the coder starts. So the tester cannot see the implementation, because it does not exist yet.

1. **Blind test generation** (`pi -p --mode json` in the tester worktree).
   - The prompt holds only the issue title and body. Never the coder's branch.
   - It asks for focused acceptance tests at `ACCEPTANCE_TEST_GLOB`, and tells the tester not to commit.
   - **Guard:** `git status --porcelain` may list only new files that match `ACCEPTANCE_TEST_GLOB`. Any other change rejects the tests, because a tester that edits product code can make its tests fail for the wrong reason.
2. **Base-commit failure gate** (no tokens, deterministic).
   - Run `ACCEPTANCE_TEST_CMD` in the tester worktree, which is still at `origin/{base branch}`. Run only the new tests, so an unrelated failure on the base cannot pass the gate.
   - If the new tests pass (exit code 0), reject them as ungrounded and re-prompt the tester once. If they still pass, the job fails.
   - Save the base failure log for the report.
   - Copy the test files to `acceptance/{number}/` in the state directory. Record each file's `git hash-object`. Remove the tester worktree.
   - Known limit: a test that does not compile also fails on the base. The base failure log goes into the report, so a human can see why it failed.
3. **Implementation** (`pi --mode rpc` in the coder worktree).
   - Create the worktree on the new branch.
   - Prompt:
     > "Implement GitHub issue #{number}: {title}
     >
     > {body}
     >
     > Follow this repository's AGENTS.md. Commit your work on the current branch. Do not push."
   - The tests are not in the coder's worktree. There is no sandbox, so this is not a hard wall: the coder could still read the state directory.
   - Verify at least one new commit exists ahead of `origin/{base branch}`.
4. **Blast-radius guard** (no tokens, deterministic).
   - Count `git diff --name-only origin/{base branch}...HEAD`. If more than `MAX_CHANGED_FILES` files changed, the job fails.
5. **Self-healing loop** (RPC session stays alive).
   - Copy the acceptance test files from the state directory into the coder worktree.
   - Run `LINT_CMD`, `TEST_CMD` and `ACCEPTANCE_TEST_CMD`.
   - If a command exits non-zero, steer the live session:
     > "Verification failed:\n{stderr/stdout}\nFix the implementation. You must NOT modify or delete the acceptance test files."
   - Cap each log at its last `MAX_LOG_LINES` lines before it goes into the prompt.
   - **Tamper check** after every coder turn: each acceptance file's `git hash-object` must match the recorded hash, and no other file may match `ACCEPTANCE_TEST_GLOB`. On a mismatch, restore the files from the state directory and count the turn as a failed retry.
   - Repeat from the guard in step 4 after each fix, up to `MAX_RETRIES`.
6. **Independent review** (`pi -p --mode json --tools read,grep,find,ls` in the review worktree).
   - Without `bash`, `edit` and `write` it cannot change files or run commands, so "read-only" is enforced by Pi, not by the prompt. The prompt holds the diff and the logs of step 5.
   - It must answer with one finding per line: `- [HIGH|MEDIUM|LOW] <claim> evidence=<path>:<line>`.
   - **Evidence check** (deterministic). A finding is rejected when its `evidence=` is missing, when the path does not exist at that commit, when the line is beyond the end of the file, or when the claim contains `tbd`, `pending`, `unverified`, `n/a`, `should work`, `should pass`, `looks right` or `seems to work`.
   - Rejected findings are dropped and counted in the report.
   - A `HIGH` finding that passes the check goes to the coder session as a fix request. Then steps 4 to 6 run again. This counts toward `MAX_RETRIES`.

### 3. Publish
1. Remove the injected acceptance test files. The coder worktree must then be clean (`git status --porcelain` is empty).
2. Push the branch to `origin`.
3. Open a draft pull request (`POST /repos/{GITHUB_REPO}/pulls`):
   - `title`: the issue title.
   - `draft`: `true`, so you decide when it is ready for review.
   - `body`: the report, then a blank line and `Closes #{number}`. GitHub links the issue to the pull request, so no comment on the issue is needed.
4. Record the number in `state.json` and remove all worktrees. The branch is pushed, so nothing is lost.

**The report** holds, in this order: the failing logs when retries ran out, the base-commit failure proof, the results of `LINT_CMD`, `TEST_CMD` and `ACCEPTANCE_TEST_CMD`, the number of retries used, tamper events, the reviewer's accepted findings with their evidence, and the number of rejected findings. A report is cut to `MAX_PR_BODY_CHARS` (60000), and the final response of the coder is the last thing to be cut.

**Retries used up:** When `MAX_RETRIES` is reached and a check still fails, push anyway and open the draft PR as usual. The report shows the failing logs first, so the work stays visible.

**On failure** (pi fails or times out, no new commit, ungrounded tests, blast radius exceeded, push or API error):
- Record the number in `state.json`.
- Keep the worktrees, so I can look at what the agent did.
- Log the reason and the worktree paths. Nothing is posted to GitHub.

---

## Open Decisions
These are not settled. The text above shows the current guess.
1. **Where the acceptance tests live.** Not committed, or committed at the path of `ACCEPTANCE_TEST_GLOB`. The text above does not commit them. Step 5 injects them to run, publish removes them, and the report holds the proof.
2. **Whether anything is ever posted on the issue.** The text above posts nothing, so a failure with no PR is only in the log.
3. **Which clone is `REPO_LOCAL_PATH`.** A dedicated clone used only by the daemon, run from a built binary, is the guess.
4. **Whether `pi` uses the user's own `pi` config.** The guess is yes, and the spec says so.
5. **How the daemon is tested.** The guess is a command for `pi`, a local bare repo as `origin`, and a GitHub API base URL with a stub server written with `std` only.
