--!strict
-- A governed preference flipped by hand comes home as an edit to the
-- line that declares it. The Dock's sugar stays sugar, and no second
-- declaration of the same key appears in any other module.
return scenario {
	name = "pull-edits-a-setting-in-place",
	cites = { "C03-02", "C03-14", "C03-16", "C03-19", "C08-05" },
	base = "lived-in",
	only = "stub",

	-- Written to take over drill 06's checks 06.6, 06.7 and 06.8.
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

		-- 4 · a person flips a governed key by hand
		sh [[/usr/bin/plutil -replace autohide -bool NO \
			"$HOME/Library/Preferences/com.apple.dock.plist"]],

		-- 5, 6 · the pull edits the declaring line in place
		run "niwa pull --all",
		expect.file("~/.config/niwa/modules/desktop.luau"):contains("autohide = false"),

		-- 7 · and one module still speaks for the key, no more
		sh [[test "$(grep -rc autohide "$HOME/.config/niwa/modules" |
			grep -v ':0' | wc -l | tr -d ' ')" = 1]],
	},
}
