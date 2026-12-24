# Plan: the pipeline waits less, refuses less, and asks a cheap judge the closed questions

## Goal
1. A turn that has nothing to answer for ends in about 2.5 s. Of 205 recorded Stop gates 158 were cut off at their
   30 s limit, and a gate that is cut off has judged nothing.
2. A Bash call or an edit that holds nothing a guard judges starts no process of that guard (`ls -la`: 29 to 0), and a
   refused call is told in its first two lines what to run instead.
3. The worktree guards refuse what reaches the trunk or destroys work, and no longer what only reads: of 176 recorded
   refusals 115 pass, and the forms that slipped through (`>|`, `time -o`, a line break after `&&`) no longer do.
4. CI runs what a push can have changed. A run whose code an earlier green run already tested runs the tests that read
   records and nothing else: 869 of the 4,352 test minutes of two months. The two slowest tests take seconds instead
   of 275 s. Every commit on main is judged, one run each, and the relay's and the phone package's own tests, which no
   workflow ran, run here.
5. A change's record is written by `scripts/change.py`, and its digest only after every obligation held. The gate had
   refused 68 commits for a stale digest, and 36 commits only closed a record.
6. A new worktree is seeded from the checkout that fits it best and builds llama.cpp once instead of twice. The object
   files that every rebuild leaves behind (4.6 GB in one worktree) are removed.
7. Closed questions go to the Gemini Decisions API, at $0.10 per million tokens, instead of to an agent. `find-code.py`
   names the functions a request is about: on 51 past changes its first 20 held 60% of the edited ones, a word search
   30%. `check-translations.py` reads changed translations back. What goes out is the request and text of `src/` that is
   already on main, and the changed translations, also before they are pushed.
8. On Linux too, the gate that judges what lands sees every line of the diff, and the guards see a command ahead of a
   long text. GNU grep stops at its first match when nobody reads its output, and the pipe it cut read as no match: an
   `unsafe` near the top of a long change passed, and so did a push, a tag or a merge before a long heredoc.

## Files that change

| File | Role |
|---|---|
| `.claude/hooks/gate-stop.sh`, `.githooks/reference-transaction`, `.githooks/installed/reference-transaction`, `scripts/check-landing.sh` | The Stop gate asks only about commits nobody has judged; CI judges what lands on main |
| `.claude/hooks/guard-*.sh`, `.claude/hooks/gate-commit.sh`, `.claude/hooks/gate-merge.sh` | Leave at once when the call holds nothing they judge |
| `.cli/hooks/*.mjs`, `.cli/lib/*.mjs`, `.claude/config/worktree-policy.json` | Read a command's parts once, for all three worktree guards |
| `scripts/check-review.sh`, `scripts/run-obligations.sh`, `scripts/mutation_sweep.py` | The same verdicts from fewer processes; a mutant that does not compile is no catch, and a mutation can name its test |
| `.github/workflows/*.yml`, `scripts/ci-reuse.py`, `scripts/change-map.py` | What a CI run may leave out, decided by main's copy; no reverse lookup of the loopback address |
| `scripts/change.py`, `scripts/check-*.sh`, `docs/sdlc/templates/*` | A record in five commands; a plan alone is enough for `modify` |
| `.claude/hooks/worktree-create.sh`, `.claude/scripts/worktree-new.mjs`, `scripts/seed-target.sh`, `scripts/prune-target.sh`, `Makefile`, `Cargo.toml` | One native build per worktree, time limits inside ten minutes, old output removed |
| `scripts/decisions.py`, `scripts/find-code.py`, `scripts/check-translations.py`, `AGENTS.md` | The judge, its two uses, and the line that says where to look |
| `docs/sdlc/*.yaml`, `docs/features/index.yaml`, `scripts/harness-metrics.sh`, `scripts/scan-notice.sh` | The new gate scripts join their risk rows; comments no longer point at documents that change 332 removed |
| `scripts/pipeline-indicators.sh`, `docs/sdlc/templates/review.yaml` | Removed: no workflow, hook or script used them, only one test and an entry of the trunk's allowlist named the first |
| `src/tests.rs` | The tests of all of the above |

## What gets looser
- A guard that cannot read a command still refuses it. Every form that now passes is one the reader recognises in full,
  and each was replayed on the recorded calls with the old guard beside it: nothing that was allowed is refused.
- Reading another session's worktree is allowed, by a call that does nothing else. This overrides requirement 2 of
  change 058 and line 33 of the spec of change 073, which refused a command for naming one: 11 of 18 recorded refusals
  only read, and the Read tool always could.
- `git reset --keep`, `git rebase --abort`, `git clean -n` and `git config --unset core.hooksPath` pass the guard
  against destroying work. The first stops at a file with changes, the last puts the hooks back.
- The git hook takes `refs/remotes/origin/main` as vouching for what it reaches. Refusing what had landed took nothing
  back: `git pull --ff-only` left the files changed and main where it was, and no branch could start from origin/main
  until somebody turned the hook off by hand. CI judges what lands instead. The ref can be written on this machine, and
  the hook does not look at who wrote it, as `gate-stop.sh` never did.
- A branch's CI run takes the word of an earlier run for a tree with the same files. In doubt everything runs, and a
  run started by hand always runs everything.

## Decisions
- The judge never decides a gate. Its answer is yes, no or unknown, and without a key or an answer every caller does
  what it did before. Classifying CI failures and checking evidence with it were measured and left out: too few cases,
  and a mistake there passes a change.
- Conversations are not sent to it. The app's own knowledge judgement stays with the CLI, for the promise that no
  conversation leaves by another way.
- Dependency units are never pruned. Nothing on disk says which one no later build will use.
- `.github/workflows/claude-review.yml` stays, with a comment that its green says nothing: it has never had a key. To
  give it one or to delete it is the owner's choice.
