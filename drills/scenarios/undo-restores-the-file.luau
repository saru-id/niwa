--!strict
-- undo reverses the most recent apply. Both files it wrote are gone
-- again, newest first, and the journal that recorded them stays where
-- it is. What the machine looked like before the apply is what L2
-- holds it to afterwards.
return scenario {
	name = "undo-restores-the-file",
	cites = { "C09-03" },
	base = "lived-in",
	only = "stub",

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.first-of-two", { content = "first" })
			niwa.file("~/.second-of-two", { content = "second" })
		]],

		-- 2
		run "niwa apply --yes",

		-- 3, 4 · both landed
		expect.file("~/.first-of-two"):exists(),
		expect.file("~/.second-of-two"):exists(),

		-- 5 · take the apply back
		run "niwa undo --yes",

		-- 6, 7 · and neither file is there any more
		expect.file("~/.first-of-two"):absent(),
		expect.file("~/.second-of-two"):absent(),

		-- 8 · the journal is not what undo reverses: it is the record
		--     that made the reversal possible
		expect.file("~/.local/state/niwa/journal.json"):exists(),
	},
}
