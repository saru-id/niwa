--!strict
-- The machine holds the release the lock pinned. Undo takes the
-- binary away, and the next apply puts it back. Then upstream
-- publishes a newer release. `update fd` moves the pin and shows the
-- move as one row, old version to new. The apply after it replaces
-- the binary, because a binary that is present is not a binary that
-- matches the pin.
--
-- Upstream serves the release before the newest while the marker in
-- the remotes directory stands, and the newest once a hand step takes
-- it away. Each release has bytes of its own, as the drill's two
-- tarballs did, so the digest moves with the version.
--
-- The drill read the row on stdout, so that update runs on pipes by
-- hand. Its file lives outside the home, where no law reads it.
return scenario {
	name = "update-moves-a-pin-as-a-reviewable-row",
	cites = { "C05-11", "C09-04", "C10-03" },
	base = "lived-in",
	only = "stub",

	retires = { "09.17", "09.18", "09.19", "09.19b", "09.20", "09.21" },

	steps = {
		-- 1 · upstream serves the release one back
		sh [[touch "$NIWA_DRILL_REMOTES/.drill-previous-release"]],

		-- 2
		given.config [[
			local niwa = require("@niwa")
			niwa.github_release { repo = "drills/fd", bin = "fd" }
		]],

		-- 3, 4
		run "niwa update",
		expect.file("~/.config/niwa/niwa.lock"):contains('version = "9.9.8"'),

		-- 5, 6 · the machine holds the pinned release's bytes
		run "niwa apply --yes",
		expect.file("~/.local/bin/fd"):contains("the drill world one release back"),

		-- 7, 8 · 09.17 · undo removes the binary the run installed
		run "niwa undo --yes",
		expect.file("~/.local/bin/fd"):absent(),

		-- 9, 10 · 09.18 · and the next apply puts it back
		run "niwa apply --yes",
		sh [[test -x "$HOME/.local/bin/fd"]],

		-- 11 · upstream publishes the newer release
		sh [[rm "$NIWA_DRILL_REMOTES/.drill-previous-release"]],

		-- 12 · 09.19, 09.19b · the pin moves, and the move is one row on
		--      stdout
		sh [[niwa update fd >"$TMPDIR/moved" 2>/dev/null
			test "$?" -eq 0 || exit 1
			grep -qF '9.9.8 → 9.9.9' "$TMPDIR/moved" || exit 1
			test "$(grep -c '→' "$TMPDIR/moved")" -eq 1]],

		-- 13, 14
		expect.file("~/.config/niwa/niwa.lock"):contains('version = "9.9.9"'),
		expect.file("~/.config/niwa/niwa.lock"):lacks("9.9.8"),

		-- 15 · 09.20
		run "niwa apply --yes",

		-- 16 · 09.21 · the binary is the newer release's, run the way
		--      the drill ran it
		sh [["$HOME/.local/bin/fd" | grep -q 'the release binary of the drill world']],
	},
}
