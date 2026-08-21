--!strict
-- Every invocation niwa makes of uname. An argv shape that is not
-- here fails the scenario that produced it.
return contract {
	tool = "uname",

	entries = {
		-- The fallback host name. niwa asks scutil first and comes
		-- here when scutil answers nothing, so both answer the same
		-- word: a stamp reads the same whichever one spoke.
		entry {
			name = "node-name",
			cite = "src/facts.rs:gather",
			argv = { "-n" },
			respond = { exit = 0, stdout = "drillhost\n" },
		},
	},
}
