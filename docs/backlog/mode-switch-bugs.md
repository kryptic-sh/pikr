# Switching modes with `:` loses or empties lists

2026-12-23

`AppState::switch_mode` builds modes its own way, apart from `app::run`. All
three were found by reading the code, not reproduced.

- **`:calc` from another mode has no rates or locale separators.** `switch_mode`
  never calls `reload_calc_sources`, and drops the calc mode before taking its
  `redraws`, so money does not convert. `app::run` reads `calc::separators` only
  when pikr starts in calc, so `[calc]` and the locale are ignored too.
  `separators` must run before any thread starts, so the fix has to read it at
  startup.
- **`:drun`, `:run` and `:ssh` empty the list on Windows.** `switch_mode` maps
  them to no mode off unix, while `app::run` builds all three on every OS.
- **`:dmenu` empties a dmenu list.** `switch_mode` collects `Dmenu` again, which
  reads stdin that is already at its end. After leaving a `--loading` list it
  would also wait on the reader thread's lock until the producer closes.

One mode constructor, shared with `app::run`, belongs to this fix. Fix it before
slices 7 and 11 of the [refactor plan](../plan/refactor.md), so it is not moved
twice.
