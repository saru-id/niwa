--!strict
-- A governed machine is split into modules the way a person keeps one.
-- Once it converges there is nothing to pull. Then a person edits a
-- managed file by hand, and `pull --all` writes the live bytes back
-- into the source the file is copied from. After that the config, the
-- machine and niwa's own reading all agree, so the plan is clean.
return scenario {
	name = "pull-brings-a-live-edit-home",
	cites = { "C03-02", "C03-04", "C03-14", "C08-09", "C08-10" },
	base = "lived-in",
	only = "stub",

	retires = { "06.1", "06.2", "06.3", "06.4", "06.5" },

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

		-- 4 · a converged machine has nothing to pull, on stdout. The
		--     drill read stdout alone, so this pull runs on pipes by
		--     hand. Its file lives outside the home, where no law
		--     reads it.
		sh [[niwa pull --all >"$TMPDIR/converged" 2>/dev/null
			test "$?" -eq 0 || exit 1
			grep -q "nothing to pull" "$TMPDIR/converged"]],

		-- 5 · a person edits the live file
		sh [[printf 'export EDITOR=nvim\nalias ll="eza -l"\n' >"$HOME/.zshrc"]],

		-- 6, 7 · the pull writes the live bytes into the source
		run "niwa pull --all",
		expect.file("~/.config/niwa/files/zshrc"):contains("alias ll"),

		-- 8 · and the three states agree
		run "niwa plan",
	},
}
