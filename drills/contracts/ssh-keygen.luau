--!strict
-- Every invocation a config the drills carry makes of ssh-keygen.
-- niwa never spawns it itself. The example config generates a key in
-- a `niwa.once`, and the shell its `niwa.run` starts finds this tool
-- on PATH.
--
-- No key is laid. niwa reads nothing the real tool would write, and
-- the once marker in the journal is what keeps the body from running
-- again. The ledger line is the evidence that the body ran.
return contract {
	tool = "ssh-keygen",
	interior = true,

	entries = {
		entry {
			name = "generate-key",
			cite = "tests/fixtures/example/modules/dev.luau:36",
			argv = { "-t", "ed25519", "-N", "", "-f", "{path}" },
			respond = { exit = 0 },
		},
	},
}
