--!strict
-- Every invocation niwa makes of tput. An argv shape that is not
-- here fails the scenario that produced it.
return contract {
	tool = "tput",

	entries = {
		-- The width niwa truncates rows against. The runner's
		-- pseudo-terminal never sends TIOCSWINSZ, so the terminal is
		-- zero columns wide and the real tput answers from whatever
		-- terminfo holds for TERM. Eighty is niwa's own fallback, and
		-- naming it here takes that guess out of the snapshots.
		entry {
			name = "cols",
			cite = "src/out.rs:detect",
			argv = { "cols" },
			respond = { exit = 0, stdout = "80\n" },
		},
	},
}
