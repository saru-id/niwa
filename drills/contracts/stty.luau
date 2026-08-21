--!strict
-- Every invocation niwa makes of stty. An argv shape that is not here
-- fails the scenario that produced it.
--
-- niwa turns the terminal's echo off around a passphrase prompt and
-- back on afterwards. The two entries are one pair: a scenario that
-- reached the first and not the second would leave its terminal
-- silent, so both are here even though a scenario reads the same
-- either way.
return contract {
	tool = "stty",

	entries = {
		entry {
			name = "echo-off",
			cite = "src/verbs/seal_key.rs:read_passphrase",
			argv = { "-echo" },
			respond = { exit = 0 },
		},

		entry {
			name = "echo-on",
			cite = "src/verbs/seal_key.rs:read_passphrase",
			argv = { "echo" },
			respond = { exit = 0 },
		},
	},
}
