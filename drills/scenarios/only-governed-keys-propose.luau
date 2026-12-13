--!strict
-- A domain the config touches for one key is not a subscription to the
-- whole domain. An app churning a key nobody governs is silence when
-- the key first appears and when it changes after that, and the
-- governed key moving still proposes. The System Settings domains
-- are watched whole, so a key nobody declared proposes once it moves
-- past what the watcher first saw. An app's own private domain is
-- never watched at all.
--
-- The drill read these pulls' stdout, so the pulls whose proposals are
-- asserted run on pipes by hand and read stdout alone. Each is the
-- only pull of its state. Their files live outside the home, where no
-- law reads them.
return scenario {
	name = "only-governed-keys-propose",
	cites = { "C03-02", "C03-12", "C03-13", "C08-18", "C08-19", "C08-20" },
	base = "lived-in",
	only = "stub",

	retires = { "06.26", "06.27", "06.28", "06.29" },

	steps = {
		-- 1
		given.config [[
			require("@self/modules/shell")
			require("@self/modules/cli")
			require("@self/modules/desktop")
		]],

		-- 2 · the modules and the source file beside them. The config
		--     governs one key of an app's domain.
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
			niwa.defaults("com.example.churner", { theme = "dark" })
			LUAU
			cat >modules/desktop.luau <<-'LUAU'
			local niwa = require("@niwa")
			niwa.dock { autohide = true, tilesize = 48 }
			LUAU]],

		-- 3
		run "niwa apply --yes",

		-- 4 · the app churns a key nobody governs
		sh [[/usr/bin/plutil -replace cachetoken -string churned \
			"$HOME/Library/Preferences/com.example.churner.plist"]],

		-- 5 · silence. The key is new, and a key's first appearance
		--     is learned silently whatever the watcher covers.
		run "niwa pull --all" { lacks = { "cachetoken" } },

		-- 6, 7 · the app churns the same key again, and it is still
		--        silence. A watcher that covered the whole domain
		--        would propose this change.
		sh [[/usr/bin/plutil -replace cachetoken -string churned-again \
			"$HOME/Library/Preferences/com.example.churner.plist"]],
		run "niwa pull --all" { lacks = { "cachetoken" } },

		-- 8 · the governed key moves
		sh [[/usr/bin/plutil -replace theme -string light \
			"$HOME/Library/Preferences/com.example.churner.plist"]],

		-- 9, 10 · and proposes, which edits the line that declares it
		sh [[niwa pull --all >"$TMPDIR/governed" 2>/dev/null
			test "$?" -eq 0 || exit 1
			grep -q 'com.example.churner theme .*dark → light' "$TMPDIR/governed"]],
		expect.file("~/.config/niwa/modules/cli.luau"):contains([[theme = "light"]]),

		-- 11 · a key in a System Settings domain nobody declared, and a
		--     key in an app's own private domain
		sh [[finder="$HOME/Library/Preferences/com.apple.finder.plist"
			private="$HOME/Library/Preferences/com.example.private.plist"
			test -f "$finder" || /usr/bin/plutil -create xml1 "$finder" || exit 1
			/usr/bin/plutil -replace ShowPathbar -bool NO "$finder" || exit 1
			/usr/bin/plutil -create xml1 "$private" || exit 1
			/usr/bin/plutil -replace mood -string calm "$private"]],

		-- 12 · the watcher first sees both, and a key it has not seen
		--      before is learned rather than proposed
		run "niwa pull --all" { lacks = { "ShowPathbar", "mood" } },

		-- 13 · both move
		sh [[/usr/bin/plutil -replace ShowPathbar -bool YES \
				"$HOME/Library/Preferences/com.apple.finder.plist" || exit 1
			/usr/bin/plutil -replace mood -string wild \
				"$HOME/Library/Preferences/com.example.private.plist"]],

		-- 14 · the settings domain proposes, and the private one is
		--      silence
		sh [[niwa pull --all >"$TMPDIR/watched" 2>/dev/null
			test "$?" -eq 0 || exit 1
			grep -q 'com.apple.finder ShowPathbar = true' "$TMPDIR/watched" || exit 1
			! grep -q mood "$TMPDIR/watched"]],
	},
}
