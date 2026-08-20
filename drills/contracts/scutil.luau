--!strict
-- Every invocation niwa makes of scutil. An argv shape that is not
-- here fails the scenario that produced it.
return contract {
	tool = "scutil",

	entries = {
		-- The host names the machine, and a stamp file carries that
		-- name. The developer machine's own name must never reach a
		-- snapshot, and every run must stamp the same word.
		entry {
			name = "local-host-name",
			cite = "src/facts.rs:gather",
			argv = { "--get", "LocalHostName" },
			respond = { exit = 0, stdout = "drillhost\n" },
		},
	},
}
