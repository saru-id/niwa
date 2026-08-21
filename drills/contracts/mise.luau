--!strict
-- Every invocation niwa makes of mise. An argv shape that is not here
-- fails the scenario that produced it.
--
-- A real install writes under mise's own installs directory, and niwa
-- reads that directory rather than mise's exit code. Contract effects
-- are not built at this version, so these entries answer and change
-- nothing.
return contract {
	tool = "mise",

	entries = {
		entry {
			name = "use-global",
			cite = "src/mise.rs:install",
			argv = { "use", "--global", "{requests...}" },
			respond = { exit = 0 },
		},

		entry {
			name = "unuse-global",
			cite = "src/mise.rs:unuse",
			argv = { "unuse", "--global", "{tool}" },
			types = { tool = "name" },
			respond = { exit = 0 },
		},

		-- The one version the drill world serves, so a lockfile
		-- resolves the same on every run.
		entry {
			name = "latest-version",
			cite = "src/mise.rs:latest",
			argv = { "latest", "{request}" },
			respond = { exit = 0, stdout = "1.0.0\n" },
		},
	},
}
