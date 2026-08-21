--!strict
-- Every invocation niwa makes of sw_vers. An argv shape that is not
-- here fails the scenario that produced it.
return contract {
	tool = "sw_vers",

	entries = {
		-- The macOS version goes into every stamp file. The developer
		-- machine's own version must never reach one, and every run
		-- must stamp the same number.
		entry {
			name = "product-version",
			cite = "src/facts.rs:gather",
			argv = { "-productVersion" },
			respond = { exit = 0, stdout = "26.0\n" },
		},
	},
}
