--!strict
-- A file stands between two formulae in the config. Program order is
-- the order, so the batch cannot reach across it: brew is asked once
-- before the file lands and once after.
return scenario {
	name = "a-file-between-two-formulae-splits-the-batch",
	cites = { "C05-06", "C07-24", "C11-01" },
	base = "lived-in",
	only = "stub",

	retires = { "03.8", "03.9" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.brew.formula "fd"
			niwa.file("~/.marker", { content = "hello\n" })
			niwa.brew.formula "jq"
		]],

		-- 2
		run "niwa apply --yes",

		-- 3 · the file split the work in two
		expect.calls("brew install"):count(2),

		-- 4, 5 · one formula each, in the order the config wrote them
		expect.calls("brew install fd"):before("brew install jq"),
		expect.file("~/.marker"):contains("hello"),
	},
}
