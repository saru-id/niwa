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
			niwa.run("true", { unless = false })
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

		-- 6 · the command is still pending
		run "niwa apply --yes",

		-- 7, 8 · and no preference was written
		expect.calls("killall Dock"):unchanged_since(step(3)),
		expect.calls("killall cfprefsd"):unchanged_since(step(3)),

		-- 9
		run "niwa apply --yes",

		-- 10, 11
		expect.calls("killall Dock"):unchanged_since(step(3)),
		expect.calls("killall cfprefsd"):unchanged_since(step(3)),

		-- 12 · the key holds the host's value. The read stands last,
		--      so no hand step parts the applies L1 pairs.
		sh [[/usr/bin/plutil -p "$HOME/Library/Preferences/com.apple.dock.plist" >"$TMPDIR/dock" || exit 1
			grep -qF '"autohide" => false' "$TMPDIR/dock"]],
	},
}
