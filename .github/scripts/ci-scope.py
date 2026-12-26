#!/usr/bin/env python3
"""Choose which ci.yml check jobs a pull request needs, from its changed files.

Reads the changed paths, one per line, on stdin. Prints two step outputs:
`run=` and one JSON object mapping each job id in JOBS to true (run it) or false
(skip it), then `deps=` and whether the linux job runs cargo-deny and
cargo-audit. Writes a Markdown table of the choices and their reasons to the
file named by $GITHUB_STEP_SUMMARY when that is set.

A path no rule below recognises selects every job: a file this script does not
know about is one it cannot prove harmless. `--all REASON` selects every choice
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
    "linux",
    "windows",
    "macos",
    "prettier",
    "fuzz",
    "e2e",
    "startup-gate",
]

# cargo-deny and cargo-audit: checks inside the linux job, not a job. They read
# only the manifests, the lockfile and deny.toml, and a new advisory can fail
# them with no change here, so a pull request that touches none of their inputs
# runs linux without them. Whatever selects DEPS must select linux too.
DEPS = "deps"

# Everything choose() decides.
CHOICES = JOBS + [DEPS]

# Jobs that lint, test or, on linux, format or check the unused dependencies of
# the whole workspace: any crate selects them.
WORKSPACE_JOBS = ["linux", "windows", "macos"]

# Jobs that build or run the pikr crate. fuzz links it into each fuzz target,
# so a change to pikr is a change to what they fuzz; xtask does not.
PIKR_JOBS = WORKSPACE_JOBS + ["fuzz", "e2e", "startup-gate"]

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
    # Read by `git blame`, not by any job.
    ".git-blame-ignore-revs",
    # Release packaging: read only by the build and publish jobs, which do
    # not run on pull requests.
    "pkg/*",
]

# Paths outside the crates that some jobs read. Checked before NOTHING.
EXTRA = {
    "deny.toml": ["linux", DEPS],
    # The linux job runs rustfmt and cargo-machete.
    "rustfmt.toml": ["linux"],
    ".prettierrc": ["prettier"],
    # cargo-machete and prettier both skip files .gitignore lists, so it can
    # change either verdict.
    ".gitignore": ["linux", "prettier"],
    # Run by apps/pikr/tests/smoke.rs, which each OS's job runs.
    "scripts/test-startup-readiness.sh": WORKSPACE_JOBS,
}

# Paths outside the crates that one job reads, by pattern rather than whole
# path. `fuzz/` is its own crate, outside the workspace and built only under
# `cargo fuzz`, so a change inside it runs the fuzz job alone: the workspace
# jobs do not read it, and cargo-deny and cargo-audit read the workspace
# lockfile rather than the fuzz crate's own.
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
    """{choice: [reasons]}; a choice with no reason is skipped."""
    reasons = {choice: [] for choice in CHOICES}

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
            select(CHOICES, f"`{path}` affects every job")
        elif crate:
            why = f"crate `{crate}` changed"
            select(CRATES[crate], why)
            if path == f"{crate}/Cargo.toml":
                select([DEPS], why)
        elif path in EXTRA:
            select(EXTRA[path], f"`{path}` changed")
        elif jobs := extra_pattern_jobs(path):
            select(jobs, f"`{path}` changed")
        elif matches(path, NOTHING):
            continue
        else:
            select(CHOICES, f"`{path}` matches no rule")
    return reasons


def summary(reasons, header):
    lines = [
        f"### PR job scope\n\n{header}\n",
        "| job | runs | why |",
        "| --- | --- | --- |",
    ]
    for choice in CHOICES:
        why = reasons[choice]
        name = "cargo-deny and cargo-audit in `linux`" if choice == DEPS else f"`{choice}`"
        lines.append(
            f"| {name} | {'yes' if why else 'skipped'} | "
            f"{'; '.join(why) if why else 'no changed file is an input'} |"
        )
    return "\n".join(lines) + "\n"


class Rules(unittest.TestCase):
    def run_for(self, *paths):
        return {j for j, why in choose(paths).items() if why}

    def test_docs_run_only_prettier(self):
        self.assertEqual(
            self.run_for("docs/backlog.md", "CHANGELOG.md", "docs/plan/README.md"),
            {"prettier"},
        )

    def test_packaging_runs_nothing(self):
        self.assertEqual(
            self.run_for(
                "pkg/nfpm/nfpm.yaml.in",
                "pkg/aur/.gitignore",
                "LICENSE",
                ".git-blame-ignore-revs",
            ),
            set(),
        )

    def test_unknown_path_runs_everything(self):
        self.assertEqual(self.run_for("docs/a.md", "scripts/new.sh"), set(CHOICES))

    def test_ci_inputs_run_everything(self):
        for p in (
            ".github/workflows/ci.yml",
            ".github/scripts/ci-scope.py",
            ".cargo/config.toml",
            "Cargo.toml",
            "Cargo.lock",
            "rust-toolchain.toml",
        ):
            self.assertEqual(self.run_for(p), set(CHOICES), p)

    def test_pikr_source_runs_the_pikr_jobs(self):
        self.assertEqual(self.run_for("apps/pikr/src/main.rs"), set(PIKR_JOBS))
        self.assertEqual(
            self.run_for("apps/pikr/src/ui/styles/default.css"), set(PIKR_JOBS)
        )
        # Each fuzz target links pikr, so pikr's source is a fuzz input too.
        self.assertIn("fuzz", self.run_for("apps/pikr/src/main.rs"))

    def test_fuzz_crate_runs_only_the_fuzz_job(self):
        # Outside the workspace, with its own lockfile: neither a workspace
        # job nor cargo-deny and cargo-audit read it.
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

    def test_crate_manifest_adds_deps(self):
        self.assertEqual(
            self.run_for("apps/pikr/Cargo.toml"), set(PIKR_JOBS) | {DEPS}
        )
        self.assertEqual(
            self.run_for("xtask/Cargo.toml"), set(WORKSPACE_JOBS) | {DEPS}
        )

    def test_root_files_select_their_jobs(self):
        expected = {
            "deny.toml": {"linux", DEPS},
            "rustfmt.toml": {"linux"},
            ".prettierrc": {"prettier"},
            ".gitignore": {"linux", "prettier"},
            "scripts/test-startup-readiness.sh": {"linux", "windows", "macos"},
        }
        self.assertEqual(set(expected), set(EXTRA))
        for path, jobs in expected.items():
            self.assertEqual(self.run_for(path), jobs, path)

    def test_choices_come_with_the_jobs_they_need(self):
        # startup-gate needs every OS's job in ci.yml, so a run choosing it
        # without one would skip it instead; deps is read by linux alone, so
        # without linux it would check nothing.
        for paths in (
            ["apps/pikr/src/main.rs"],
            ["apps/pikr/Cargo.toml"],
            ["xtask/src/main.rs"],
            ["xtask/Cargo.toml"],
            ["Cargo.lock"],
            *([p] for p in EXTRA),
        ):
            chosen = self.run_for(*paths)
            if "startup-gate" in chosen:
                self.assertLessEqual({"linux", "windows", "macos"}, chosen, paths)
            if DEPS in chosen:
                self.assertIn("linux", chosen, paths)

    def test_every_choice_has_a_scoped_rule(self):
        # Each choice is chosen by some path short of the select-everything
        # rules, so none is reachable only through them.
        self.assertEqual(
            self.run_for("apps/pikr/Cargo.toml", "docs/backlog.md"), set(CHOICES)
        )


def main():
    args = sys.argv[1:]
    if args == ["--self-test"]:
        result = unittest.main(argv=[sys.argv[0]], exit=False).result
        sys.exit(0 if result.wasSuccessful() else 1)
    if args[:1] == ["--all"] and len(args) == 2:
        reasons = {choice: [args[1]] for choice in CHOICES}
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
    print("run=" + json.dumps({job: bool(reasons[job]) for job in JOBS}))
    print("deps=" + json.dumps(bool(reasons[DEPS])))


if __name__ == "__main__":
    main()
