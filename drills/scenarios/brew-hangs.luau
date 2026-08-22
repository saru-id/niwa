--!strict
-- brew never answers. Every child of niwa is on a deadline, so the
-- wait ends on niwa's own clock, the report says the tool did not
-- finish, and the run halts instead of cascading past the package.
return scenario {
	name = "brew-hangs",
	cites = { "C07-15" },
	base = "lived-in",
	only = "stub",

	wounds = stub {
		brew = on_install { behavior.hang(), during = step(2) },
	},

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.before-the-hang", { content = "before" })
			niwa.brew.formula "hello"
			-- The barrier: it proves the run halted rather than
			-- carrying on past a package that never landed.
			niwa.file("~/.after-the-hang", { content = "made it" })
		]],

		-- 2 · brew is asked, and says nothing at all
		run "niwa apply --yes" {
			exit = 1,
			deadline = "20s",
			snapshot = "brew-hang-report",
		},

		-- 3 · the run halted at the wedged tool
		expect.file("~/.after-the-hang"):absent(),

		-- 4 · the behavior's step has passed; the world is healed
		run "niwa apply --yes" { snapshot = "healed-apply" },

		-- 5 · the healed run finished the work the wedged one left
		expect.file("~/.after-the-hang"):exists(),
	},
}
