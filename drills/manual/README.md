# The manual tier

These are the checks no gate runs. Most of them need something no
machine the drills boot can give: an Apple ID, a screen somebody is
looking at, a terminal a person is typing into. The rest are waiting
for a scenario to take them over, one check at a time. Run
them by hand on a machine you own before a release, and record the
date and result in the release notes. The `drills/[0-9]*.sh` glob
never matches this directory.

## Checks

1. **The watcher's notification.** Change a tracked preference in
   System Settings; a notification appears within seconds and names
   the change. Only the appearing is left here: the real-world drill
   `watcher-fires` loads the agent with `niwa init`, reads launchd
   holding the job, moves a preference by hand and reads the record
   the woken run leaves, then uninstalls and finds `launchctl list |
   grep rs.niwa` empty. What no machine the drills boot can answer is
   whether anything reached a screen.
2. **mas honesty.** Declare a `niwa.mas.app`. The declaration
   validates and counts; plan and apply answer Unchecked ("not yet
   checkable in this build") whether signed in or not — the provider
   is a stub and must never pretend otherwise.
3. **Permission checklist.** A `niwa.permission` entry deep-links
   into System Settings. niwa never claims the permission is granted;
   ticking it off is the person's act, in the dashboard.
4. **Real notification appearance.** The watcher's notification uses
   the system's own appearance and honors Focus modes. Nothing
   blinks and nothing repeats within a five-second window.
5. **Terminal matrix.** The dashboard and plan render correctly in
   Terminal.app, Ghostty, and over ssh: marks align, color roles map
   onto the terminal's palette, `NO_COLOR` strips color everywhere.
6. **OSC 8 locations.** In Ghostty or iTerm, `niwa explain` renders
   the source location as a clickable link; over ssh with a plain
   TERM it is plain text.
7. **The analyzer.** On a machine with `luau-analyze` on its PATH,
   run `niwa check` on a config as `niwa init` left it. It exits 0.
   Then add a line that runs but does not type check, such as
   `local count: number = "two"`. `niwa check` prints the analyzer's
   own words and exits non-zero. Without the
   analyzer, the cargo test `check_says_plainly_when_the_analyzer_is_missing`
   holds the one sentence that says the deeper checks were skipped.
8. **Homebrew is not locked.** Declare one formula and nothing else,
   and run `niwa update`. It answers `nothing to update · the lock
   already agrees`, and writes no formula into `niwa.lock`. The lockfile
   section of the site's page on machines says the same: Homebrew
   formulae and casks install whatever they say today.
