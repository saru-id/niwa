--!strict
-- Three formulae in one list, and brew is asked once. Two singles
-- written one after the other coalesce the same way, without the
-- config saying so.
--
-- That the receipts landed is read back through niwa rather than off
-- the Cellar: what niwa calls installed comes from the receipt on disk
-- and from nothing else, so a plan that finds nothing pending is the
-- receipts, seen from the side the claim is about.
return scenario {
	name = "a-list-is-one-brew-invocation",
	cites = { "C03-20", "C05-08", "C07-26", "C07-27" },
	base = "lived-in",
	only = "stub",

	retires = { "03.1", "03.2", "03.3", "03.4", "03.19" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.brew.formula { "fd", "ripgrep", "jq" }
		]],

		-- 2
		run "niwa apply --yes",

		-- 3, 4 · the whole list was one invocation, and the only one
		expect.calls("brew install fd ripgrep jq"):count(1),
		expect.calls("brew install"):count(1),

		-- 5 · all three receipts landed, read back through niwa
		run "niwa plan",

		-- 6 · two singles, written one after the other
		given.config [[
			local niwa = require("@niwa")
			niwa.brew.formula "fzf"
			niwa.brew.formula "zoxide"
		]],

		-- 7
		run "niwa apply --yes",

		-- 8 · and they coalesced without being asked to
		expect.calls("brew install fzf zoxide"):count(1),
	},
}
