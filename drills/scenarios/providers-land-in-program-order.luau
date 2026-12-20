--!strict
-- The config declares a mise toolchain and then an npm global that
-- needs it. Coalescing is per provider, and the order between two
-- providers is the order the config wrote them, never a flush list
-- fixed somewhere in niwa.
return scenario {
	name = "providers-land-in-program-order",
	cites = { "C05-10", "C07-29", "C11-01" },
	base = "lived-in",
	only = "stub",

	retires = { "05.8", "05.9" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.mise.tool { deno = "latest" }
			niwa.npm.global { "needs-node" }
		]],

		-- 2 · a machine that has npm and mise on it has their trees
		sh [[mkdir -p $HOME/.npm-global/lib/node_modules $HOME/.local/share/mise/installs]],

		-- 3 · a toolchain with no pin is a doctor failure
		run "niwa update",

		-- 4
		run "niwa apply --yes",

		-- 5 · the toolchain was installed before the package needing it
		expect.calls("mise use --global"):before("npm install -g"),
	},
}
