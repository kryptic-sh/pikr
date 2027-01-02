# Resume 0.12.0 refactor, accept-latency, and release batch

2027-01-02

Paused for a machine reboot. Last commit with a green full gate on `main` is
`01da99a`. All testing runs through GitHub PR CI (at most 2 active PRs at a
time; no local cargo builds while machine load is high), using Gemini Hydrogen
for coding and Neon for review.

Open PRs and parked branches (all pushed, zero local worktrees left):

- **PR #53** (`work/fix-startup-script`, `b646c2e`): CI green (6/6 required
  checks passed). Ready to land.
- **PR #54** (`work/fix-rates-torn-write`, `41de326`): CI verdict still owed
  (Windows, macOS, prettier, and 2 fuzz targets passed; Linux, e2e, and 2 fuzz
  targets were still queued on runners).
- **PR #55** (`work/s1-e2e-isolation`, `0584e33`, refactor slice 1 Parts A & B):
  CI verdict still owed (Windows passed; remaining jobs queued).
- **Parked branch `work/fix-mode-switch`** (`0c0796c`): passed Round 2 Neon
  review (0 blockers, 0 nits); pushed without a PR to stay within the 2-PR CI
  cap. Rebase onto Batch 1 once PR #53–#55 clear CI and verify via PR.
- **Parked branch `work/s3-ssh-split`** (`953953a`):
  `git mv modes/ssh.rs -> modes/ssh/mod.rs` only; extraction of `glob.rs`,
  `known_hosts.rs`, and `terminal.rs` has not started yet.

Remaining work for the `0.12.0` release:

1. Check CI verdicts on PR #54 and PR #55, test `work/fix-mode-switch` via PR,
   and fast-forward `main` for Batch 1.
2. Complete [refactor.md](../plan/refactor.md) slices 2–19 (all 4 owner
   decisions are recorded in the plan).
3. Implement [accept-launch-latency.md](accept-launch-latency.md) after slice 9
   so `ui/run` is not moved or cut twice.
4. Prune the backlog and cut `0.12.0` via BCTP (minor bump for the breaking CLI
   flag renames in slice 15).
