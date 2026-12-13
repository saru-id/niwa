--!strict
-- Every invocation niwa makes of ioreg. An argv shape that is not
-- here fails the scenario that produced it.
return contract {
	tool = "ioreg",

	entries = {
		-- niwa reads the hardware UUID out of this dump to identify
		-- the machine. A fixed UUID per machine keeps a stamp the same
		-- on every run and keeps the developer's real one out of a
		-- sandbox. Two machines of one scenario answer with two.
		--
		-- A registry that names no UUID is the other path: niwa then
		-- keeps an id of its own in its state directory and reads it
		-- back on every run. A scenario that holds that path lays the
		-- marker under the home by hand, before the first verb that
		-- reads the id. A real Mac keeps this fact outside any home,
		-- and the stub world has no other place a hand step can reach.
		entry {
			name = "platform-device",
			cite = "src/stamp.rs:machine_id",
			argv = { "-rd1", "-c", "IOPlatformExpertDevice" },
			respond = {
				{ when = laid("{home}/.drill-no-platform-uuid"), exit = 0 },
				{
					when = otherwise,
					exit = 0,
					stdout = '    | "IOPlatformUUID" = "{hardware}"\n',
				},
			},
		},
	},
}
