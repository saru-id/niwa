--!strict
-- A module sets the Dock's autohide to true and branches on the
-- result: when the key changed, it declares a file. The host file sets
-- the key to false and wins. The module's declaration answers with the
-- verdict of the host's declaration: the plan pass compares the host's
-- value with the machine, and the execute pass answers with that same
-- verdict. So both passes take the branch: the first apply makes
-- the file the plan promised, and the plan after it is empty. The key
-- is written once, with the host's value, and the Dock restarts once.
return scenario {
	name = "a-branch-on-an-overridden-key-goes-one-way",
	cites = { "C01-01", "C04-03" },
	base = "lived-in",
	only = "stub",

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			require("@self/modules/desktop")
			niwa.host()
		]],

		-- 2 · the module and its branch, and the host file for this machine
		sh [[mkdir -p "$HOME/.config/niwa/modules" "$HOME/.config/niwa/hosts" || exit 1
			printf '%s\n' 'local niwa = require("@niwa")' 'local dock = niwa.dock { autohide = true }' \
				'if dock.changed then' '	niwa.file("~/.branched", { content = "taken" })' 'end' \
				>"$HOME/.config/niwa/modules/desktop.luau" || exit 1
			printf '%s\n' 'local niwa = require("@niwa")' 'niwa.dock { autohide = false }' \
				>"$HOME/.config/niwa/hosts/drillhost.luau"]],

		-- 3
		run "niwa apply --yes",

		-- 4 · the first apply did all the plan promised
		run "niwa plan" { exit = 0 },

		-- 5
		run "niwa apply --yes",

		-- 6, 7
		expect.file("~/.branched"):contains("taken"),
		expect.calls("killall Dock"):count(1),

		-- 8 · one write of the key, with the host's value
		sh [[/usr/bin/plutil -p "$HOME/Library/Preferences/com.apple.dock.plist" >"$TMPDIR/dock" || exit 1
			grep -qF '"autohide" => false' "$TMPDIR/dock" || exit 1
			test "$(grep -cF '"identity": "defaults:com.apple.dock:autohide"' \
				"$HOME/.local/state/niwa/journal.json")" = 1]],
	},
}
