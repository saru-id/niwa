--!strict
-- Every invocation niwa makes of id. An argv shape that is not here
-- fails the scenario that produced it.
return contract {
	tool = "id",

	entries = {
		-- The account's full name goes into every stamp file. The
		-- developer's own name must never reach one, and every run
		-- must stamp the same word.
		entry {
			name = "full-name",
			cite = "src/facts.rs:gather",
			argv = { "-F" },
			respond = { exit = 0, stdout = "drilluser\n" },
		},

		-- doctor asks launchd about the watcher, and launchd wants
		-- the user id in the target it is asked about.
		entry {
			name = "user-id",
			cite = "src/verbs/doctor.rs:doctor",
			argv = { "-u" },
			respond = { exit = 0, stdout = "501\n" },
		},
	},
}
