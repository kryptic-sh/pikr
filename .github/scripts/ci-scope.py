#!/usr/bin/env python3
"""Choose which ci.yml check jobs a pull request needs, from its changed files.

Reads the changed paths, one per line, on stdin. Prints one JSON object mapping
each job id in JOBS to true (run it) or false (skip it), and writes a Markdown
table of the choices and their reasons to the file named by
$GITHUB_STEP_SUMMARY when that is set.

A path no rule below recognises selects every job: a file this script does not
know about is one it cannot prove harmless. `--all REASON` selects every job
without reading stdin (pushes, tags and manual runs). `--self-test` checks the
rules against fixed path lists.

Follows krypt's .github/scripts/ci-scope.py. The workspace is pikr and xtask,
which depends on nothing in it, so there is no crate graph to walk: a change to
pikr selects everything that builds or runs pikr, and a change to xtask only
the jobs that cover the whole workspace.
"""

import json
import os
import sys
import unittest
from fnmatch import fnmatch

# Every job in ci.yml that this script gates, in its order there. ci-result
# fails the run when its needs and this list differ, so a new job must be
# added to both; one gated on a name missing here would read null and be
# skipped on every event.
JOBS = [
    "fmt",
    "prettier",
    "clippy",
    "deny",
    "audit",
    "machete",
    "fuzz",
    "test",
    "smoke",
    "e2e",
    "startup-gate",
]

# Jobs that format, lint, test or check the unused dependencies of the whole
# workspace: any crate selects them. deny and audit read only the manifests
# and the lockfile, so a crate's Cargo.toml selects them on their own.
WORKSPACE_JOBS = ["fmt", "clippy", "machete", "test"]

# Jobs that build or run the pikr crate. fuzz links it into each fuzz target,
# so a change to pikr is a change to what they fuzz; xtask does not.
PIKR_JOBS = WORKSPACE_JOBS + ["fuzz", "smoke", "e2e", "startup-gate"]

# Workspace members, by directory, and the jobs a change inside each selects.
CRATES = {
    "apps/pikr": PIKR_JOBS,
    "xtask": WORKSPACE_JOBS,
}

# Paths that change what every job builds or how it runs. `dir/*` covers
# everything under dir.
EVERYTHING = [
    ".github/workflows/*",
    ".github/scripts/*",
    ".cargo/*",
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
]

# The files the prettier job checks, by extension, wherever they are.
PRETTIER_FILES = ["*.md", "*.yml", "*.yaml"]

# Paths no check job reads, beyond prettier's check of the markdown among them.
NOTHING = [
    "docs/*",
    "*.md",
    "LICENSE",
    # Release packaging: read only by the build and publish jobs, which do
    # not run on pull requests.
    "pkg/*",
]

# Paths outside the crates that some jobs read. Checked before NOTHING.
EXTRA = {
    # audit reads only the manifests and the lockfile, not deny's config.
    "deny.toml": ["deny"],
    "rustfmt.toml": ["fmt"],
    ".prettierrc": ["prettier"],
    # cargo-machete and prettier both skip files .gitignore lists, so it can
    # change either verdict.
    ".gitignore": ["machete", "prettier"],
    # Run by apps/pikr/tests/smoke.rs, which the test job runs.
    "scripts/test-startup-readiness.sh": ["test"],
}

# Paths outside the crates that one job reads, by pattern rather than whole
# path. `fuzz/` is its own crate, outside the workspace and built only under
# `cargo fuzz`, so a change inside it runs the fuzz job alone: the workspace
# jobs do not read it, and deny/audit read the workspace lockfile rather than
# the fuzz crate's own.
EXTRA_PATTERNS = {
    "fuzz/*": ["fuzz"],
}


def matches(path, patterns):
    """`dir/*` covers everything under dir; other patterns match the whole
    path, and a pattern without a slash matches a root-level file only."""
    return any(
        path.startswith(p[:-1]) if p.endswith("/*") else fnmatch(path, p)
        for p in patterns
        if "/" in p or "/" not in path
    )


def extra_pattern_jobs(path):
    """The jobs an EXTRA_PATTERNS rule selects for `path`, or None."""
    return next(
        (jobs for pattern, jobs in EXTRA_PATTERNS.items() if matches(path, [pattern])),
        None,
    )


def crate_of(path):
    """The workspace member directory `path` is inside, or None."""
    for crate in CRATES:
        if path.startswith(crate + "/"):
            return crate
    return None


def choose(paths):
    """{job: [reasons]}; a job with no reason is skipped."""
    reasons = {job: [] for job in JOBS}

    def select(jobs, why):
        for job in jobs:
            if why not in reasons[job]:
                reasons[job].append(why)

    for path in paths:
        # Prettier checks these files wherever they live, so it is chosen by
        # extension alongside whatever the path's own rule selects.
        if any(fnmatch(path.rsplit("/", 1)[-1], p) for p in PRETTIER_FILES):
            select(["prettier"], f"`{path}` is checked by prettier")
        crate = crate_of(path)
        if matches(path, EVERYTHING):
            select(JOBS, f"`{path}` affects every job")
        elif crate:
            why = f"crate `{crate}` changed"
            select(CRATES[crate], why)
            if path == f"{crate}/Cargo.toml":
                select(["deny", "audit"], why)
        elif path in EXTRA:
            select(EXTRA[path], f"`{path}` changed")
        elif jobs := extra_pattern_jobs(path):
            select(jobs, f"`{path}` changed")
        elif matches(path, NOTHING):
            continue
        else:
            select(JOBS, f"`{path}` matches no rule")
    return reasons


def summary(reasons, header):
    lines = [
        f"### PR job scope\n\n{header}\n",
        "| job | runs | why |",
        "| --- | --- | --- |",
    ]
    for job in JOBS:
        why = reasons[job]
        lines.append(
            f"| `{job}` | {'yes' if why else 'skipped'} | "
            f"{'; '.join(why) if why else 'no changed file is an input of this job'} |"
        )
    return "\n".join(lines) + "\n"


class Rules(unittest.TestCase):
    def run_for(self, *paths):
        return {j for j, why in choose(paths).items() if why}

    def test_docs_run_only_prettier(self):
        self.assertEqual(
            self.run_for("docs/backlog.md", "CHANGELOG.md", "docs/plan/00-index.md"),
            {"prettier"},
        )

    def test_packaging_runs_nothing(self):
        self.assertEqual(
            self.run_for("pkg/homebrew/pikr.rb.in", "pkg/aur/PKGBUILD-bin.in", "LICENSE"),
            set(),
        )

    def test_unknown_path_runs_everything(self):
        self.assertEqual(self.run_for("docs/a.md", "scripts/new.sh"), set(JOBS))

    def test_ci_inputs_run_everything(self):
        for p in (
            ".github/workflows/ci.yml",
            ".github/scripts/ci-scope.py",
            ".cargo/config.toml",
            "Cargo.toml",
            "Cargo.lock",
            "rust-toolchain.toml",
        ):
            self.assertEqual(self.run_for(p), set(JOBS), p)

    def test_pikr_source_runs_the_pikr_jobs(self):
        self.assertEqual(self.run_for("apps/pikr/src/main.rs"), set(PIKR_JOBS))
        self.assertEqual(
            self.run_for("apps/pikr/src/ui/styles/default.css"), set(PIKR_JOBS)
        )
        # Each fuzz target links pikr, so pikr's source is a fuzz input too.
        self.assertIn("fuzz", self.run_for("apps/pikr/src/main.rs"))

    def test_fuzz_crate_runs_only_the_fuzz_job(self):
        # Outside the workspace, with its own lockfile: no workspace job and
        # neither advisory check reads it.
        self.assertEqual(
            self.run_for(
                "fuzz/Cargo.toml",
                "fuzz/Cargo.lock",
                "fuzz/fuzz_targets/calc_expr.rs",
                "fuzz/seed-corpus.sh",
                "fuzz/seeds/calc_expr/addition",
            ),
            {"fuzz"},
        )

    def test_xtask_runs_the_workspace_jobs(self):
        self.assertEqual(self.run_for("xtask/src/main.rs"), set(WORKSPACE_JOBS))

    def test_crate_manifest_adds_deny_and_audit(self):
        self.assertEqual(
            self.run_for("apps/pikr/Cargo.toml"), set(PIKR_JOBS) | {"deny", "audit"}
        )
        self.assertEqual(
            self.run_for("xtask/Cargo.toml"), set(WORKSPACE_JOBS) | {"deny", "audit"}
        )

    def test_root_files_select_their_jobs(self):
        expected = {
            "deny.toml": {"deny"},
            "rustfmt.toml": {"fmt"},
            ".prettierrc": {"prettier"},
            ".gitignore": {"machete", "prettier"},
            "scripts/test-startup-readiness.sh": {"test"},
        }
        self.assertEqual(set(expected), set(EXTRA))
        for path, jobs in expected.items():
            self.assertEqual(self.run_for(path), jobs, path)

    def test_startup_gate_never_runs_without_test(self):
        # startup-gate needs test in ci.yml, so a run choosing it without test
        # would skip it instead.
        for paths in (
            ["apps/pikr/src/main.rs"],
            ["xtask/src/main.rs"],
            ["Cargo.lock"],
            *([p] for p in EXTRA),
        ):
            chosen = self.run_for(*paths)
            if "startup-gate" in chosen:
                self.assertIn("test", chosen, paths)

    def test_every_job_has_a_scoped_rule(self):
        # Each job is chosen by some path short of the select-everything
        # rules, so none is reachable only through them.
        self.assertEqual(
            self.run_for("apps/pikr/Cargo.toml", "docs/backlog.md"), set(JOBS)
        )


def main():
    args = sys.argv[1:]
    if args == ["--self-test"]:
        result = unittest.main(argv=[sys.argv[0]], exit=False).result
        sys.exit(0 if result.wasSuccessful() else 1)
    if args[:1] == ["--all"] and len(args) == 2:
        reasons = {job: [args[1]] for job in JOBS}
        header = f"Every job runs: {args[1]}."
    elif not args:
        paths = [line.strip() for line in sys.stdin if line.strip()]
        reasons = choose(paths)
        header = f"Chosen from the files this pull request changes ({len(paths)})."
    else:
        sys.exit("usage: ci-scope.py [--all REASON | --self-test] < changed-paths")
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as f:
            f.write(summary(reasons, header))
    print(json.dumps({job: bool(why) for job, why in reasons.items()}))


if __name__ == "__main__":
    main()
