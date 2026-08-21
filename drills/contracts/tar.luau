--!strict
-- Every invocation niwa makes of tar. An argv shape that is not here
-- fails the scenario that produced it.
return contract {
	tool = "tar",

	entries = {
		-- niwa unpacks a release asset it downloaded. curl refuses
		-- every download in the drill world, so nothing reaches this
		-- entry; it is here because the call is real.
		entry {
			name = "unpack-asset",
			cite = "src/release.rs:extract_binary",
			argv = { "-xzf", "{archive}", "-C", "{into}" },
			respond = { exit = 0 },
		},
	},
}
