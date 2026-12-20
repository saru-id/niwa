--!strict
-- Every invocation a config the drills carry makes of nvim. niwa never
-- spawns nvim itself. The example config runs the plugin sync through
-- `niwa.run`, and the shell that run starts finds this tool on PATH.
--
-- The sync changes nothing niwa reads, so the answer changes nothing
-- either. The ledger line is the evidence that the run fired.
return contract {
	tool = "nvim",
	interior = true,

	entries = {
		entry {
			name = "plugin-sync",
			cite = "tests/fixtures/example/modules/dev.luau:20",
			argv = { "--headless", "+Lazy! sync", "+qa" },
			respond = { exit = 0 },
		},
	},
}
