--!strict
-- Three formulae as one list, then the same three cut apart by two
-- files. Batching is an optimisation and never a difference: the
-- machine the split run leaves satisfies the batched declaration
-- exactly, which is the batched run's own machine read back.
return scenario {
	name = "batched-and-split-land-the-same-machine",
	cites = { "C07-28", "X-04" },
	base = "lived-in",
	only = "stub",

	retires = { "03.20" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.brew.formula { "fd", "ripgrep", "jq" }
		]],

		-- 2, 3 · one invocation, and the machine it leaves is converged
		run "niwa apply --yes",
		run "niwa plan",

		-- 4 · back to a machine with none of them, and no memory of
		--     having installed any
		sh [[rm -rf "$HOMEBREW_PREFIX/Cellar" "$HOME/.local/state/niwa"]],

		-- 5 · the same three, cut apart by two files
		given.config [[
			local niwa = require("@niwa")
			niwa.brew.formula "fd"
			niwa.file("~/.cut", { content = "the batch barrier\n" })
			niwa.brew.formula "ripgrep"
			niwa.file("~/.cut2", { content = "another barrier\n" })
			niwa.brew.formula "jq"
		]],

		-- 6
		run "niwa apply --yes",

		-- 7 · one invocation batched, three split
		expect.calls("brew install"):count(4),

		-- 8 · and the batched declaration is satisfied by what the
		--     split run left
		given.config [[
			local niwa = require("@niwa")
			niwa.brew.formula { "fd", "ripgrep", "jq" }
		]],
		run "niwa plan",
	},
}
