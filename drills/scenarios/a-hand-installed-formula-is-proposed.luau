--!strict
-- A formula a person asked brew for by hand is proposed as a line in
-- the one module that already declares formulae. A formula that came
-- along as somebody's dependency is never proposed at all. Homebrew
-- tells the two apart in its receipts, and so does niwa, so the
-- machine here is the receipts a hand step lays.
return scenario {
	name = "a-hand-installed-formula-is-proposed",
	cites = { "C03-10", "C03-13", "C08-03" },
	base = "lived-in",
	only = "stub",

	-- Written to take over drill 06's checks 06.9, 06.10 and 06.11.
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

		-- 4 · one formula installed on request, one as a dependency
		sh [[cellar="$HOMEBREW_PREFIX/Cellar"
			mkdir -p "$cellar/htop/3.0.0" "$cellar/libdep/1.0.0" || exit 1
			echo '{"installed_on_request":true}' \
				>"$cellar/htop/3.0.0/INSTALL_RECEIPT.json" || exit 1
			echo '{"installed_on_request":false}' \
				>"$cellar/libdep/1.0.0/INSTALL_RECEIPT.json"]],

		-- 5, 6 · the requested one lands in the module that speaks brew
		run "niwa pull --all",
		expect.file("~/.config/niwa/modules/cli.luau"):contains([["htop"]]),

		-- 7 · the dependency lands nowhere in the config
		expect.tree("~/.config/niwa"):lacks("libdep"),
	},
}
