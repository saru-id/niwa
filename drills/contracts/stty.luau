--!strict
-- Every invocation niwa makes of stty. An argv shape that is not here
-- fails the scenario that produced it.
--
-- niwa turns the terminal's echo off around a passphrase prompt and
-- back on afterwards, over a real pty. No drill machine has a terminal
-- to prompt at, so no current scenario reaches either call; both
-- entries are here because the pair is real. They are a pair: reaching
-- the first without the second would leave a terminal with its echo
-- off.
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
