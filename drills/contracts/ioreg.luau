--!strict
-- Every invocation niwa makes of ioreg. An argv shape that is not
-- here fails the scenario that produced it.
return contract {
	tool = "ioreg",

	entries = {
		-- niwa reads the hardware UUID out of this dump to identify
		-- the machine. One fixed UUID keeps a stamp the same on every
		-- run and keeps the developer's real one out of a sandbox.
		entry {
			name = "platform-device",
			cite = "src/stamp.rs:machine_id",
			argv = { "-rd1", "-c", "IOPlatformExpertDevice" },
			respond = {
				exit = 0,
				stdout = '    | "IOPlatformUUID" = "00000000-0000-0000-0000-00000000D411"\n',
			},
		},
	},
}
