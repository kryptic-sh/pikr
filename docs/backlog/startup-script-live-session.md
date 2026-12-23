# The startup script asks to run in the live session

2026-12-23

The usage text of `scripts/test-startup-readiness.sh` says to run it inside the
graphical session being measured, and it types with `wtype`. AGENTS.md "GUI"
forbids GUI checks on the live desktop. Either the script starts its own
headless compositor or its text changes.
