# Check whether CI still needs the Node 24 opt-in

2026-12-14

`ci.yml` sets `FORCE_JAVASCRIPT_ACTIONS_TO_NODE24` for `mlugg/setup-zig`, whose
latest release, v2.2.1, still declares `node20` (checked 2026-12-23). GitHub's
June 2026 switch of the default to Node 24 has passed, so check whether the
variable still does anything, and drop it and its comment if not.
