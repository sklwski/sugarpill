# Local Software Factory — Verification, Blind Testers & RPC Steering

## Goal
Upgrade the Rust daemon of `jira-to-gitlab.md` with verification principles inspired by **Agensh** (*"healthy distrust: no agent grades its own work"*):
1. **Blind Acceptance Tester:** A separate agent writes acceptance tests against the base commit without ever seeing the implementation.
2. **Base-Commit Gate:** New acceptance tests must *fail* on `origin/main` before they are trusted to validate the feature branch.
3. **Interactive Steering (`--mode rpc`):** Keep the coder session alive over JSON-RPC (`stdin`/`stdout`) so the Rust daemon can feed back failing test outputs and enforce self-healing retries.
4. **Deterministic Daemon Guards:** Enforce protected paths, blast-radius limits, and evidence-backed review output in Rust code rather than relying solely on prompts.

This upgrade adds no new crate. Glob matching uses git pathspecs (`':(glob)<pattern>'`), and checksums use `git hash-object`.

---

## New Configuration (`.env`)
```env
LINT_CMD=cargo clippy -- -D warnings
TEST_CMD=cargo test
# {KEY} is replaced with the Jira key. Runs only the blind acceptance tests.
ACCEPTANCE_TEST_CMD=cargo test --test acceptance_{KEY}
# Optional: the Jira custom field that holds acceptance criteria, for example customfield_10050.
JIRA_ACCEPTANCE_FIELD=
# Comma-separated globs. List the test configuration too, so the coder cannot switch the tests off.
PROTECTED_PATHS=.gitlab-ci.yml,.pi/**,Cargo.toml,deploy/**
MAX_CHANGED_FILES=50
MAX_RETRIES=3
```

Commands run with `bash -lc` in the worktree, with the same `env_remove` of tokens as `pi` in `jira-to-gitlab.md`.

---

## Upgrade 1: Pi RPC Driver (`src/pi_rpc.rs`)
Replace one-shot `pi -p --mode json` calls for the implementation loop with `pi --mode rpc`:
- Spawn `pi --mode rpc` with piped `stdin` and `stdout` and `kill_on_drop(true)`.
- Start reading `stdout` before the first command, so a fast run cannot be missed.
- Send `{"id": "<n>", "type": "prompt", "message": "..."}`. Wait for the `response` with the same `id`, and fail if `success` is `false`.
  - If its `data.disposition` is `"handled"`, no run started, so do not wait for events.
- Stream JSONL events until `agent_settled`, not `agent_end`. Pi can still retry, recover or compact after `agent_end`.
- Keep the process alive across verification gates so follow-up failure logs can be injected into the *same* session context via subsequent `prompt` commands (up to `MAX_RETRIES`).
- When finished, close `stdin`. Send `{"type": "abort"}` first only if a run is still active.
- Apply `PI_TIMEOUT_SECS` to each prompt. On timeout, send `abort`, then kill the process.

---

## Upgrade 2: Two-Worktree Blind Tester Pipeline (Jira -> MR)
For every Jira ticket, create **two** isolated worktrees off `origin/{DEFAULT_BASE_BRANCH}`, one after the other:
- `worktree_tester`: `~/.local/state/sugarpill/worktrees/{KEY}-test`
- `worktree_coder`: `~/.local/state/sugarpill/worktrees/{KEY}`, on the branch from `jira-to-gitlab.md`

The tester runs and is removed before the coder starts. So the tester cannot see the implementation, because it does not exist yet.

### Step-by-Step Verification Ladder (Cheap -> Costly)
1. **Blind Test Generation (`worktree_tester`, `pi -p --mode json`):**
   - Provide **only** the Jira ticket summary, description, and acceptance criteria (from `JIRA_ACCEPTANCE_FIELD` when set, else from the description). Never the coder's branch.
   - Prompt Pi to write focused acceptance tests in a dedicated path (`tests/acceptance_{KEY}.*`), citing the specific requirement in comments. It must not commit.
   - **Guard:** `git status --porcelain` may only list new files that match `tests/acceptance_{KEY}.*`. Any other change rejects the tests, because a tester that edits product code can make its tests fail for the wrong reason.
2. **Base-Commit Failure Gate (0 tokens, deterministic):**
   - Run `ACCEPTANCE_TEST_CMD` on `worktree_tester`, which is still at `origin/{DEFAULT_BASE_BRANCH}`. Run only the new tests, so an unrelated failure on the base cannot pass the gate.
   - **Rule:** If the new tests *pass* on the base commit (exit code 0), reject them as ungrounded/tautological and re-prompt the blind tester once. If they still pass, abort and flag the ticket for human clarification with a Jira comment.
   - Save the base failure log for the report.
   - Copy the test files to the daemon's state directory, outside `REPO_LOCAL_PATH` (`~/.local/state/sugarpill/acceptance/{KEY}/`). Record each file's `git hash-object`. Remove `worktree_tester`.
   - Known limit: a test that does not compile also fails on the base. The base failure log goes into the MR, so a human can see why it failed.
3. **Implementation (`worktree_coder` via `--mode rpc`):**
   - The coder Pi session implements the ticket and commits.
   - The tests are not in its worktree. There is no sandbox, so this is not a hard wall: the coder could still read the state directory.
4. **Static & Blast-Radius Guards (0 tokens, deterministic):**
   - Inspect `git diff --name-only origin/{DEFAULT_BASE_BRANCH}...HEAD` in `worktree_coder`.
   - **Blast-radius limit:** If more than `MAX_CHANGED_FILES` files changed, halt and comment on Jira requesting human intervention.
   - **Protected paths:** Run the same diff with each `PROTECTED_PATHS` glob as a `':(glob)<pattern>'` pathspec. If any file matches, prefix the MR title with `[NEEDS-OWNER-APPROVAL]` and add the label `needs-owner-approval`.
   - The label only informs. The block that holds is GitLab's: CODEOWNERS on those paths and "code owner approval" on the protected branch.
5. **Blind Test Injection & Self-Healing Loop (`worktree_coder` via `--mode rpc`):**
   - Copy `tests/acceptance_{KEY}.*` from the state directory into `worktree_coder`.
   - Run `LINT_CMD`, `TEST_CMD` and `ACCEPTANCE_TEST_CMD` in `worktree_coder`.
   - If any command exits non-zero, steer the live `worktree_coder` RPC session:
     > "Verification failed:\n{stderr/stdout}\nFix the implementation. You must NOT modify or delete `tests/acceptance_{KEY}.*`."
   - Cap each log at its last 200 lines before it goes into the prompt, so a long log cannot fill the context.
   - **Tamper check** after every coder turn: each acceptance file's `git hash-object` must match the recorded hash, and no other file may match `tests/acceptance_{KEY}.*`. On a mismatch, restore the files from the state directory and count the turn as a failed retry.
   - Re-run steps 4 and 5 after each fix.
6. **Independent Reviewer Gate (Separate Worktree):**
   - Add a worktree at the coder's `HEAD` with `git worktree add --detach ~/.local/state/sugarpill/worktrees/{KEY}-review <sha>`.
   - Run a fresh `pi -p --mode json --tools read,grep,find,ls` session there. Without `bash`, `edit` and `write` it cannot change files or run commands, so "read-only" is enforced by Pi, not by the prompt. Give it the diff and the verification logs from step 5 in the prompt.
   - Require one finding per line: `- [HIGH|MEDIUM|LOW] <claim> evidence=<path>:<line>`.
   - **Evidence check (deterministic):** a finding is rejected when:
     - its `evidence=` is missing;
     - the path does not exist at that commit, or the line is beyond the end of the file;
     - the claim contains `tbd`, `pending`, `unverified`, `n/a`, `should work`, `should pass`, `looks right` or `seems to work`.
   - Rejected findings are dropped and counted in the report.
   - A `HIGH` finding that passes the check goes to the coder session as a fix request. Then steps 4 to 6 run again. This counts toward `MAX_RETRIES`.
7. **Publish:**
   - The worktree must be clean (`git status --porcelain` is empty). The daemon commits the acceptance tests as `Add acceptance tests`.
   - Push the branch and open the draft GitLab MR with the full verification report: base failure proof, pass logs, protected-path status, reviewer findings with evidence, and the number of rejected findings.
   - Clean up all worktrees.
   - **Retries used up:** If `MAX_RETRIES` is reached and a check still fails, push anyway and open the draft MR as usual. Its report shows the failing logs first, so the work stays visible.
