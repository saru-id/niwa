--!strict
-- uninstall removes niwa and leaves the machine standing. The file
-- the config declared stays, the config repo stays, and the journal
-- and its undo archives stay: removing the undo history is what
-- --purge is for, and nothing else. L6 holds the binary itself to
-- being gone, which no path assertion inside the home can see.
return scenario {
	name = "uninstall-keeps-the-journal",
	cites = { "C11-04", "C13-02" },
	base = "lived-in",
	only = "stub",

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.kept-after-uninstall", { content = "the machine's own" })
		]],

		-- 2
		run "niwa apply --yes",

		-- 3
		expect.file("~/.kept-after-uninstall"):exists(),

		-- 4
		run "niwa uninstall",

		-- 5 · what the config laid down is the machine's, not niwa's
		expect.file("~/.kept-after-uninstall"):exists(),

		-- 6 · the undo history outlives the tool that wrote it
		expect.file("~/.local/state/niwa/journal.json"):exists(),

		-- 7 · and the config repo is the person's
		expect.file("~/.config/niwa/init.luau"):exists(),
	},
}
