--!strict
-- A live file a person edited carries a token that reads like a
-- credential. The gate holds that file back by name, with the line and
-- the shape it saw, and the pull still exits clean. The token never
-- reaches the repository, the journal or the screen. A setting flipped
-- in the same moment still comes home, so the rest of the pull
-- proceeded.
return scenario {
	name = "a-secret-is-held-back-from-pull",
	cites = { "C09-08", "C09-11", "C09-14", "C09-15" },
	base = "lived-in",
	only = "stub",

	retires = { "06.15", "06.16" },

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

		-- 4 · a person pastes a token into the live file, and flips a
		--     governed setting
		sh [[printf 'export EDITOR=nvim\nexport GH=ghp_AbCdEfGhIjKlMnOpQrStUvWxYz012345\n' \
				>"$HOME/.zshrc" || exit 1
			/usr/bin/plutil -replace autohide -bool NO \
				"$HOME/Library/Preferences/com.apple.dock.plist"]],

		-- 5 · the pull exits clean and names what it held back, on
		--     stdout. The drill read stdout alone, so this pull, the
		--     one that holds the token back, runs on pipes by hand.
		--     The gate names the token's shape by its prefix and four
		--     characters more, and nothing past them reaches either
		--     stream. The files live outside the home, where no law
		--     reads them.
		sh [[niwa pull --all >"$TMPDIR/held" 2>"$TMPDIR/held-err"
			test "$?" -eq 0 || exit 1
			grep -qF "~/.zshrc held back: line 2 looks like a GitHub personal access token (ghp_AbCd…); the rest of the pull proceeded" \
				"$TMPDIR/held" || exit 1
			! grep -q "ghp_AbCdE" "$TMPDIR/held" "$TMPDIR/held-err"]],

		-- 6, 7 · the source keeps the bytes it had, and no file in the
		--        repository holds the token
		expect.file("~/.config/niwa/files/zshrc"):lacks("ghp_"),
		expect.file("~/.config/niwa/files/zshrc"):contains("export EDITOR=nvim\n"),
		expect.tree("~/.config/niwa"):lacks("ghp_"),

		-- 8 · nor does the journal
		expect.file("~/.local/state/niwa/journal.json"):lacks("ghp_"),

		-- 9 · the setting came home in the same pull
		expect.file("~/.config/niwa/modules/desktop.luau"):contains("autohide = false"),
	},
}
