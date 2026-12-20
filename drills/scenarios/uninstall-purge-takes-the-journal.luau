--!strict
-- `uninstall --purge` is the one way to ask for the undo history too.
-- The journal and its archives go with the tool, and the machine
-- stays as it stands: the file the config laid down is the machine's.
-- L6 holds the binary and the journal to being gone, and everything
-- else the scenario put there to staying. No watcher and no shared
-- data ever stood on this machine, so L6 holds nothing about them
-- here.
--
-- The drill purged a machine it had already uninstalled once, so its
-- watcher and shared data were gone before the purge. Neither moves
-- the journal: uninstall removes the state directory whenever it
-- stands. One uninstall is the one L6 judges.
return scenario {
	name = "uninstall-purge-takes-the-journal",
	cites = { "C03-22", "C11-04", "C13-02" },
	base = "lived-in",
	only = "stub",

	retires = { "11.37" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.kept-after-purge", { content = "the machine's own" })
		]],

		-- 2
		run "niwa apply --yes",

		-- 3 · the journal stands before the purge
		expect.file("~/.local/state/niwa/journal.json"):contains("kept-after-purge"),

		-- 4, 5 · 11.37
		run "niwa uninstall --purge",
		expect.file("~/.local/state/niwa"):absent(),

		-- 6 · what the config laid down is the machine's, not niwa's
		expect.file("~/.kept-after-purge"):contains("the machine's own"),
	},
}
