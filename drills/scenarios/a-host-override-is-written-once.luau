--!strict
-- A module sets the Dock's autohide to true, and the host file sets it
-- to false. The host file wins, merged per key. A command whose guard
-- never holds is pending on every apply, so every apply runs its
-- execute pass, and that pass meets the module's declaration as well
-- as the host's.
--
-- The first apply writes the key once, with the host's value, and
-- restarts the Dock once. The second and third applies run the
-- command again, and they write no preference and restart nothing.
--
-- The command adds a line to a file in $TMPDIR each time it runs.
-- $TMPDIR is the machine's own temporary directory, under its root
-- and outside the home, the bin, the Homebrew prefix and the managed
-- preferences. Those four are all a law reads, so no law reads the
-- file, and L1 does not see the command move the machine. A hand step
-- would part the second apply from the third, so those two read their
-- own screens: one change each. The file is read after the first
-- apply and after the last.
return scenario {
	name = "a-host-override-is-written-once",
	cites = { "C01-01", "C04-03" },
	base = "lived-in",
	only = "stub",

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			require("@self/modules/desktop")
			niwa.run('echo ran >>"$TMPDIR/runs"', { unless = false })
			niwa.host()
		]],

		-- 2 · the module, and the host file for this machine
		sh [[mkdir -p "$HOME/.config/niwa/modules" "$HOME/.config/niwa/hosts" || exit 1
			printf '%s\n' 'local niwa = require("@niwa")' 'niwa.dock { autohide = true }' \
				>"$HOME/.config/niwa/modules/desktop.luau" || exit 1
			printf '%s\n' 'local niwa = require("@niwa")' 'niwa.dock { autohide = false }' \
				>"$HOME/.config/niwa/hosts/drillhost.luau"]],

		-- 3
		run "niwa apply --yes",

		-- 4, 5 · one preference write, so one restart of each
		expect.calls("killall Dock"):count(1),
		expect.calls("killall cfprefsd"):count(1),

		-- 6 · the key holds the host's value, and the journal holds one
		--     step for it. A write of the module's value and then the
		--     host's would leave the same value and restart each process
		--     once, so the step count is what tells one write from two.
		--     The command ran once. This hand step parts steps 3 and 7,
		--     so L1 pairs 7 and 10.
		sh [[/usr/bin/plutil -p "$HOME/Library/Preferences/com.apple.dock.plist" >"$TMPDIR/dock" || exit 1
			grep -qF '"autohide" => false' "$TMPDIR/dock" || exit 1
			test "$(grep -cF '"identity": "defaults:com.apple.dock:autohide"' \
				"$HOME/.local/state/niwa/journal.json")" = 1 || exit 1
			test "$(grep -cx ran "$TMPDIR/runs")" = 1]],

		-- 7 · the command is still pending, and it is the one change.
		--     An apply with nothing to do prints no summary.
		run "niwa apply --yes" { contains = { "· 1 changed ·" } },

		-- 8, 9 · and no preference was written
		expect.calls("killall Dock"):unchanged_since(step(3)),
		expect.calls("killall cfprefsd"):unchanged_since(step(3)),

		-- 10
		run "niwa apply --yes" { contains = { "· 1 changed ·" } },

		-- 11, 12
		expect.calls("killall Dock"):unchanged_since(step(3)),
		expect.calls("killall cfprefsd"):unchanged_since(step(3)),

		-- 13 · the key still holds the host's value, and the command
		--      ran once in each of the three applies. The read stands
		--      last, so it parts neither of the later applies from the
		--      other.
		sh [[/usr/bin/plutil -p "$HOME/Library/Preferences/com.apple.dock.plist" >"$TMPDIR/dock" || exit 1
			grep -qF '"autohide" => false' "$TMPDIR/dock" || exit 1
			test "$(grep -cx ran "$TMPDIR/runs")" = 3]],
	},
}
