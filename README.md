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
It takes the Jira tickets assigned to you, runs `pi` coding agents on them in git worktrees, and opens GitLab merge requests.

**Status:** specs only, no code yet.

- [specs/SPEC_V1.md](specs/SPEC_V1.md): the Rust MVP, from ticket to merge request.
- [specs/SPEC_V2.md](specs/SPEC_V2.md): blind testers and the sugar pill gate.
- [AGENTS.md](AGENTS.md): how the code stays dreadfully simple.
