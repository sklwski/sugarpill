# sugarpill

> **sugar pill** *noun*, /ˈʃʊɡ.ə ˌpɪl/
>
> a pill containing only sugar that is given to someone who is told that it is a particular medicine, either to make that person feel as if they are getting better or to compare the effect of the particular medicine when given to others
>
> *Some participants in the group are getting sugar pills instead of real medication so scientists can compare the results.*
>
> Source: [Cambridge Dictionary](https://dictionary.cambridge.org/dictionary/english/sugar-pill)

Every new test gets the sugar pill first: the base commit, without the change.
A test that passes on the sugar pill proves nothing, so it is thrown away.
Only a test that fails on the base and passes on the change counts.

sugarpill is a small local daemon.
It takes the GitHub issues assigned to you, runs `pi` coding agents on them in git worktrees, and opens draft pull requests.

**Status:** specs only, no code yet.

- [specs/github-issue-to-pr.md](specs/github-issue-to-pr.md): the Rust MVP, from GitHub issue to pull request.
- [specs/jira-to-gitlab.md](specs/jira-to-gitlab.md): the same from Jira ticket to GitLab merge request.
- [specs/blind-testers.md](specs/blind-testers.md): blind testers and the sugar pill gate.
- [AGENTS.md](AGENTS.md): how the code stays dreadfully simple.

Sugarpill is licensed under the [MIT license](LICENSE).

## Known limitations

sugarpill does not sandbox the agent.
The agent runs with the environment and the file access of the daemon, which are yours.
It can read your environment variables and your files, such as `~/.ssh` and `~/.config`.
Run the agent command inside a sandbox, and keep the GitHub App key where the agent cannot read it.
