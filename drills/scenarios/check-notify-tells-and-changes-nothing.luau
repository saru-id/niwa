--!strict
-- The watcher's whole vocabulary is `check --notify`. A governed
-- setting moved by hand is posted as one notification that names it.
-- The watcher changes nothing: the setting keeps the value the person
-- gave it, and the config keeps the value it declared.
return scenario {
	name = "check-notify-tells-and-changes-nothing",
	cites = { "C03-07", "C08-01", "C08-14", "C08-17", "C11-02", "C13-01", "C13-06" },
	base = "lived-in",
	only = "stub",

	-- Written to take over drill 06's checks 06.20, 06.21, 06.22 and
	-- 06.23.
	steps = {
		-- 1
		given.config [[
			require("@self/modules/shell")
			require("@self/modules/cli")
			require("@self/modules/desktop")
		]],

		-- 2 · the modules and the source file beside them
		sh [[cd "$HOME/.config/niwa" || exit 1
			mkdir -p files modules || exit 1
			printf 'export EDITOR=nvim\n' >files/zshrc || exit 1
			cat >modules/shell.luau <<-'LUAU' || exit 1
			local niwa = require("@niwa")
			niwa.file("~/.zshrc", { source = "@self/files/zshrc" })
			LUAU
			cat >modules/cli.luau <<-'LUAU' || exit 1
			local niwa = require("@niwa")
			niwa.brew.formula { "fd" }
			LUAU
			cat >modules/desktop.luau <<-'LUAU'
			local niwa = require("@niwa")
			niwa.dock { autohide = true, tilesize = 48 }
			LUAU]],

		-- 3
		run "niwa apply --yes",

		-- 4 · the apply posted nothing, so every notification the
		--     ledger holds from here on is the check's
		expect.calls("osascript"):count(0),

		-- 5 · a person moves a governed setting by hand
		sh [[/usr/bin/plutil -replace tilesize -integer 64 \
			"$HOME/Library/Preferences/com.apple.dock.plist"]],

		-- 6, 7, 8 · the check exits clean and posts one notification,
		--           which names the setting
		run "niwa check --notify",
		expect.calls("osascript -e"):count(1),
		expect.file("~/.notifications"):contains("com.apple.dock tilesize changed"),

		-- 9 · the setting keeps the value the person gave it
		sh [[/usr/bin/plutil -p "$HOME/Library/Preferences/com.apple.dock.plist" |
			grep -q '"tilesize" => 64']],

		-- 10 · and the config keeps the value it declared
		expect.file("~/.config/niwa/modules/desktop.luau"):contains("tilesize = 48"),
	},
}
