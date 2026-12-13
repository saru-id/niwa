--!strict
-- A fresh machine, from the first verb to the last. init scans what
-- the package manager already holds into a starter config that
-- describes this machine, wires the watcher and makes the config a git
-- repository. The skeleton checks clean as written, and a second init
-- refuses. The starter applies and settles. export, migrate and self
-- update answer. uninstall takes the binary, the watcher and the
-- shared data, and leaves the machine, the config and the journal.
--
-- The drill read stdout and stderr apart, so every verb whose words it
-- read runs on pipes by hand and reads one stream alone. Their files
-- live outside the home, where no law reads them.
--
-- Day one ran init, the first apply and a plan through the copy the
-- installer laid, which was a copy of the binary under test. Here they
-- run that binary itself. A verb through the installed copy is the
-- real world's: day-one-rehearsal applies through the published
-- release the installer laid.
return scenario {
	name = "a-fresh-machine-from-init-to-uninstall",
	cites = {
		"C01-02",
		"C01-05",
		"C03-22",
		"C04-01",
		"C04-02",
		"C04-08",
		"C04-10",
		"C06-02",
		"C08-14",
		"C10-08",
		"C10-12",
		"C11-04",
		"C12-13",
		"C13-01",
		"C13-02",
		"C13-05",
		"C13-08",
		"C13-09",
		"C13-10",
		"C13-13",
		"C13-15",
	},
	base = "lived-in",
	only = "stub",

	retires = {
		"11.1",
		"11.2",
		"11.3",
		"11.4",
		"11.5",
		"11.6",
		"11.7",
		"11.8",
		"11.9",
		"11.10",
		"11.11",
		"11.20",
		"11.21",
		"11.23",
		"11.29",
		"11.30",
		"11.31",
		"11.32",
		"11.33",
		"11.34",
		"11.35",
		"11.36",
		"12.12",
		"12.13",
		"12.14",
	},

	steps = {
		-- 1 · the package manager holds a formula asked for by name, a
		--     formula only another one needed, and a cask
		sh [[prefix="$HOMEBREW_PREFIX"
			mkdir -p "$prefix/Cellar/jq/1.7.1" \
				"$prefix/Cellar/oniguruma/6.9.9" \
				"$prefix/Caskroom/kitty/0.32.0" || exit 1
			echo '{"installed_on_request":true}' \
				>"$prefix/Cellar/jq/1.7.1/INSTALL_RECEIPT.json" || exit 1
			echo '{"installed_on_request":false}' \
				>"$prefix/Cellar/oniguruma/6.9.9/INSTALL_RECEIPT.json"]],

		-- 2 · 11.1, 12.12
		run "niwa init",

		-- 3–9 · 11.2, the whole skeleton. The lock is beyond the drill:
		--       C04-01 names it, and no check held it.
		expect.file("~/.config/niwa/init.luau"):contains([[require("@self/modules/inbox")]]),
		expect.file("~/.config/niwa/.luaurc"):contains([["aliases"]]),
		expect.file("~/.config/niwa/modules/inbox.luau"):contains("Staging"),
		expect.file("~/.config/niwa/files"):dir(),
		expect.file("~/.config/niwa/secrets"):dir(),
		expect.file("~/.config/niwa/hosts"):dir(),
		expect.file("~/.config/niwa/niwa.lock"):contains("Written by niwa"),

		-- 10, 11 · 11.3, the formula asked for and not the one it needed
		expect.file("~/.config/niwa/modules/cli.luau"):contains([["jq"]]),
		expect.file("~/.config/niwa/modules/cli.luau"):lacks("oniguruma"),

		-- 12 · 11.4
		expect.file("~/.config/niwa/modules/apps.luau"):contains([["kitty"]]),

		-- 13 · 11.5
		expect.file("~/.config/niwa/hosts/drillhost.luau"):contains([[niwa.hostname("drillhost")]]),

		-- 14, 15 · 11.6, the types where .luaurc points
		expect.file("~/.config/niwa/.luaurc"):contains("niwa/types"),
		expect.file("~/.local/share/niwa/types/init.luau"):contains(
			"Type definitions for the niwa config API"
		),

		-- 16, 17 · 11.7, the watcher's plist and the call that loaded it
		expect.file("~/Library/LaunchAgents/rs.niwa.watcher.plist"):contains("rs.niwa.watcher"),
		expect.calls("launchctl bootstrap"):count(1),

		-- 18 · 11.8
		expect.file("~/.config/niwa/.git"):dir(),

		-- 19 · 11.9, the skeleton as init wrote it
		run "niwa check",

		-- 20 · 11.10, 11.11 · a second init refuses, on stderr
		sh [[niwa init >/dev/null 2>"$TMPDIR/second-init"
			test "$?" -eq 1 || exit 1
			grep -q "already holds a config" "$TMPDIR/second-init"]],

		-- 21 · the drill's applied file came from its tag branch, which
		--      the tag scenario holds. One file declared here stands in
		--      for it, so the uninstall has a file of the machine's own
		--      to leave. The starter is committed, the way a person
		--      keeps it.
		sh [[cd "$HOME/.config/niwa" || exit 1
			printf '%s\n' 'niwa.file("~/.applied", { content = "yes" })' >>modules/inbox.luau || exit 1
			git add -A || exit 1
			git commit -qm starter]],

		-- 22 · 11.20, 12.13
		run "niwa apply --yes",

		-- 23 · 12.14 · the rehearsal ends in sync
		run "niwa plan",

		-- 24, 25 · 11.21, the one formula the starter adds, read after
		--          the first apply. The receipt lies in the brew prefix,
		--          outside the home.
		expect.calls("brew install luau-lsp"):count(1),
		sh [[test -d "$HOMEBREW_PREFIX/Cellar/luau-lsp"]],

		-- 26 · 11.23 · the first apply settled the starter, read on stdout
		sh [[niwa >"$TMPDIR/settled" 2>/dev/null
			test "$?" -eq 0 || exit 1
			grep -q "in sync" "$TMPDIR/settled"]],

		-- 27, 28 · beyond the drill · the starter applied twice more, with
		--          nothing between, which L1 holds to changing almost
		--          nothing (C01-01)
		run "niwa apply --yes",
		run "niwa apply --yes",

		-- 29 · 11.29
		sh [[niwa export >/dev/null 2>&1
			test "$?" -eq 1]],

		-- 30 · 11.30, 11.31 · the document is on stdout
		sh [[niwa export --markdown >"$TMPDIR/export" 2>/dev/null
			test "$?" -eq 0 || exit 1
			grep -q '^# drillhost' "$TMPDIR/export" || exit 1
			grep -q '^## cli' "$TMPDIR/export" || exit 1
			grep -q 'brew.formula:jq' "$TMPDIR/export"]],

		-- 31 · 11.32
		sh [[niwa migrate >"$TMPDIR/migrate" 2>/dev/null
			test "$?" -eq 0 || exit 1
			grep -q 'nothing to migrate' "$TMPDIR/migrate"]],

		-- 32 · 11.33
		sh [[niwa self update >"$TMPDIR/self-update" 2>/dev/null
			test "$?" -eq 1 || exit 1
			grep -q 'no release channel' "$TMPDIR/self-update"]],

		-- 33 · 11.34
		run "niwa uninstall",

		-- 34 · 11.35 · the binary is gone. The machine's PATH holds its
		--      own bin and the two system directories, and the binary
		--      stood in that bin. L6 holds the same path.
		sh [[! command -v niwa >/dev/null]],

		-- 35, 36 · 11.35 · the watcher and the shared data are gone
		expect.file("~/Library/LaunchAgents/rs.niwa.watcher.plist"):absent(),
		expect.file("~/.local/share/niwa"):absent(),

		-- 37, 38 · 11.36 · the journal and the applied file stay
		expect.file("~/.local/state/niwa/journal.json"):contains("brew.formula:luau-lsp"),
		sh [[grep -qx yes "$HOME/.applied"]],
	},
}
