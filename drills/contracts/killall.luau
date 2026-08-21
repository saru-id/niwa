--!strict
-- Every invocation niwa makes of killall. An argv shape that is not
-- here fails the scenario that produced it.
return contract {
	tool = "killall",

	entries = {
		-- One entry covers cfprefsd and every application a defaults
		-- write asks to restart: niwa spells them the same way, and
		-- the drill world restarts nothing.
		entry {
			name = "restart-process",
			cite = "src/engine.rs:settle_restarts",
			argv = { "{process}" },
			respond = { exit = 0 },
		},
	},
}
