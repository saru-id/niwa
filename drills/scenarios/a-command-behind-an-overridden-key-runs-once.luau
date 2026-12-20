--!strict
-- A module sets the Dock's autohide to true, and runs a command when
-- the result says the key changed. The host file sets the key to false
-- and wins. The module's declaration answers with the verdict of the
-- host's declaration: the plan pass compares the host's value with the
-- machine, and the execute pass answers with that same verdict. So the
-- command runs on the apply that writes the host's value, and on no
-- apply after it, and the plan after that apply is empty.
--
-- The command adds a line to a file in $TMPDIR each time it runs.
-- $TMPDIR is the machine's own temporary directory, outside the four
-- places a law reads, so no law reads the file. The init declares a
-- file too. A hand step removes it before the second and the third
-- apply, so each of them has work and runs its execute pass, and that
-- pass meets the module's declaration. Each reads its own screen: one
-- change, which is the file.
return scenario {
	name = "a-command-behind-an-overridden-key-runs-once",
	cites = { "C01-01", "C04-03" },
	base = "lived-in",
	only = "stub",

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			require("@self/modules/desktop")
			niwa.file("~/.marker", { content = "here" })
			niwa.host()
		]],

		-- 2 · the module and its command, and the host file for this machine
		sh [[mkdir -p "$HOME/.config/niwa/modules" "$HOME/.config/niwa/hosts" || exit 1
			printf '%s\n' 'local niwa = require("@niwa")' 'local dock = niwa.dock { autohide = true }' \
				'if dock.changed then' "	niwa.run('echo ran >>\"\$TMPDIR/runs\"')" 'end' \
				>"$HOME/.config/niwa/modules/desktop.luau" || exit 1
			printf '%s\n' 'local niwa = require("@niwa")' 'niwa.dock { autohide = false }' \
				>"$HOME/.config/niwa/hosts/drillhost.luau"]],

		-- 3
		run "niwa apply --yes",

		-- 4 · the first apply did all the plan promised
		run "niwa plan" { exit = 0 },

		-- 5 · the command ran once, and the file goes again
		sh [[test "$(grep -cx ran "$TMPDIR/runs")" = 1 || exit 1
			rm "$HOME/.marker"]],

		-- 6
		run "niwa apply --yes" { contains = { "· 1 changed ·" } },

		-- 7
		sh [[test "$(grep -cx ran "$TMPDIR/runs")" = 1 || exit 1
			rm "$HOME/.marker"]],

		-- 8
		run "niwa apply --yes" { contains = { "· 1 changed ·" } },

		-- 9 · still once, and one write of the key, with the host's value
		sh [[test "$(grep -cx ran "$TMPDIR/runs")" = 1 || exit 1
			/usr/bin/plutil -p "$HOME/Library/Preferences/com.apple.dock.plist" >"$TMPDIR/dock" || exit 1
			grep -qF '"autohide" => false' "$TMPDIR/dock" || exit 1
			test "$(grep -cF '"identity": "defaults:com.apple.dock:autohide"' \
				"$HOME/.local/state/niwa/journal.json")" = 1]],

		-- 10
		expect.calls("killall Dock"):count(1),
	},
}
