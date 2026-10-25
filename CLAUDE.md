@AGENTS.md

## Claude Code

- Self-review: when you open a draft pull request, spawn a sub-agent, give it
  only the pull request number or branch name, and ask it to review the
  change against these rules. Fix what it finds before anyone else reviews.
- Plans: the plan of a piece of work belongs in `docs/plans/`, committed with
  that work. A plan Claude Code writes elsewhere is a draft of it.
