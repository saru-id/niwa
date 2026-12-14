--!strict
-- Day one's first three verbs, on a machine whose package manager
-- holds nothing. init scans an empty prefix, so each package module of
-- the starter says it found none yet and declares nothing of its own.
-- The starter is committed, the way a person keeps it, and then it
-- applies and settles.
--
-- The drill ran these verbs through the copy the installer laid, which
-- was a copy of the binary under test. Here they run the build's own
-- binary from the machine's bin. The installed copy's run is the real
-- world's: day-one-rehearsal applies through the published release
-- the installer laid.
return scenario {
	name = "an-empty-machine-inits-applies-and-settles",
	cites = { "C01-05", "C04-02" },
	base = "lived-in",
	only = "stub",

	retires = {
		"12.12",
		"12.13",
		"12.14",
	},

	steps = {
		-- 1 · the package manager holds no formula and no cask
		sh [[test -z "$(ls -A "$HOMEBREW_PREFIX/Cellar" "$HOMEBREW_PREFIX/Caskroom" 2>/dev/null)"]],

		-- 2 · 12.12
		run "niwa init",

		-- 3, 4 · the starter describes a machine it found nothing on
		expect.file("~/.config/niwa/modules/cli.luau"):contains("(scanned: none yet)"),
		expect.file("~/.config/niwa/modules/apps.luau"):contains("(scanned: none yet)"),

		-- 5 · the starter as init wrote it, committed
		sh [[cd "$HOME/.config/niwa" || exit 1
			git add -A || exit 1
			git commit -qm "day one"]],

		-- 6 · 12.13
		run "niwa apply --yes",

		-- 7 · 12.14 · the rehearsal ends in sync
		run "niwa plan",
	},
}
