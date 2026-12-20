--!strict
-- `niwa add brew` installs the formula and writes its line into the
-- one module that already declares formulae, in one motion. The config
-- stays the source of truth: the line is there to read afterwards.
--
-- `niwa fmt` then gives every module one style. A module a person
-- indented by hand comes out indented the way niwa writes its own
-- lines, and the module add wrote into comes out unchanged.
return scenario {
	name = "add-installs-and-writes-the-line",
	cites = { "C03-19", "C08-06", "C08-13", "C08-22" },
	base = "lived-in",
	only = "stub",

	retires = { "06.17", "06.18", "06.19", "06.24", "06.25" },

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

		-- 4, 5, 6, 7 · add installs the formula once and writes the
		--              line where brew lives
		run "niwa add brew ripgrep",
		expect.calls("brew install ripgrep"):count(1),
		sh [[test -f "$HOMEBREW_PREFIX/Cellar/ripgrep/1.0.0/INSTALL_RECEIPT.json"]],
		expect.file("~/.config/niwa/modules/cli.luau"):contains([["ripgrep"]]),

		-- 8 · a module a person indented by hand
		sh [[printf 'local niwa = require("@niwa")\nniwa.dock {\n        autohide = true,\n}\n' \
			>"$HOME/.config/niwa/modules/messy.luau"]],

		-- 9 · the module add wrote its line into, as niwa left it. The
		--     copy lives outside the home, where no law reads it.
		sh [[cp "$HOME/.config/niwa/modules/cli.luau" "$TMPDIR/cli.before"]],

		-- 10, 11 · fmt gives the hand-indented module niwa's own
		--          indentation. The newlines in the needle hold the line
		--          whole, so eight spaces of indentation cannot pass for
		--          two.
		run "niwa fmt",
		expect.file("~/.config/niwa/modules/messy.luau"):contains("\n  autohide = true,\n"),

		-- 12 · and leaves the module niwa wrote byte for byte as it
		--      was, so a line niwa writes is already in the one style
		sh [[cmp "$TMPDIR/cli.before" "$HOME/.config/niwa/modules/cli.luau"]],
	},
}
