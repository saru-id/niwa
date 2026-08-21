--!strict
-- Undoing a preference write puts the domain back as it was, and
-- "as it was" covers a domain that was not there at all.
--
-- The second apply adds a key to a domain the machine already lives
-- with and invents a domain of its own. The undo takes its own key
-- out of each: the lived-in domain keeps the key that stood before,
-- and the invented one goes, file and all, because a preference file
-- holding nothing claims a domain exists.
--
-- The generator found this. The first batch it drew declared a
-- domain, applied it and undid it, and L2 read a file on the machine
-- that had not been there before the apply.
return scenario {
	name = "an-undone-defaults-write-leaves-no-domain",
	cites = { "C09-03", "C09-04" },
	base = "lived-in",
	only = "stub",

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.defaults("dev.drill.lived", { owner = "the machine" })
		]],

		-- 2 · a machine with preferences on it has the folder they
		--     live in
		sh [[mkdir -p $HOME/Library/Preferences]],

		-- 3 · the domain the machine comes to live with
		run "niwa apply --yes",

		-- 4 · a key on top of that one, and a domain nothing has ever
		--     heard of
		given.config [[
			local niwa = require("@niwa")
			niwa.defaults("dev.drill.lived", { owner = "the machine", size = 12 })
			niwa.defaults("dev.drill.fresh", { keep = true })
		]],

		-- 5
		run "niwa apply --yes",

		-- 6, 7 · both domains hold what was declared
		expect.file("~/Library/Preferences/dev.drill.fresh.plist"):exists(),
		expect.file("~/Library/Preferences/dev.drill.lived.plist"):contains("size"),

		-- 8 · take the second apply back
		run "niwa undo --yes",

		-- 9 · the domain that apply invented is gone, file and all
		expect.file("~/Library/Preferences/dev.drill.fresh.plist"):absent(),

		-- 10, 11 · and the one the machine came with keeps the key it
		--          had and loses only the one the apply added
		expect.file("~/Library/Preferences/dev.drill.lived.plist"):contains("owner"),
		expect.file("~/Library/Preferences/dev.drill.lived.plist"):lacks("size"),
	},
}
