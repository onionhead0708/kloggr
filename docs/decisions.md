# Decisions

Places where kloggr deliberately differs from klogg, and why. klogg stays the
spec of record (see `CLAUDE.md`). Every intentional difference is recorded
so it isn't "fixed" back later by mistake.

Each decision is a file in [`decisions/`](decisions/), named by the UTC time it was written,
so the folder lists them oldest first. Each one gives what klogg does, what kloggr does,
why, and where the code is.

To find one, search the folder, e.g. `grep -ril "wheel" docs/decisions/`. To list every
decision with its title, newest first:

```bash
for f in $(ls -r docs/decisions/*.md); do echo "$(basename "$f" .md): $(head -n1 "$f" | sed 's/^# //')"; done
```

There is no list of the decisions in this file on purpose: every PR adding a decision
inserted its line at the same place, so any two such PRs conflicted here.

## Adding a decision

1. Create `docs/decisions/yyyyMMdd-hhmmss-short-topic.md`, named with the current UTC time
   (`date -u +%Y%m%d-%H%M%S`) and a few lowercase words of the topic joined by `-`.
2. Start it with `# Topic`, then the paragraphs **klogg:**, **kloggr:**, **Why:** and
   **Code:**, as in the other entries. Several small related differences can share one file.
3. `cargo test -p kloggr-core --test decisions` checks every file's name and its
   `# Topic` line. The *Decisions* workflow runs it even for PRs that change only
   documentation. Nothing needs regenerating, so decisions never conflict.

To change a decision, edit its file; give it a new file only when the decision itself
changes, and say in the new one which entry it replaces.
