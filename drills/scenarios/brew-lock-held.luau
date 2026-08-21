--!strict
-- brew refuses because another brew holds its lock. The run halts at
-- the failure instead of cascading past it, the report says what was
-- reached and what was not, and a re-run finishes the work.
return scenario {
	name = "brew-lock-held",
	cites = { "C07-15", "C07-17", "C07-18" },
	base = "lived-in",

	world = stub {
		brew = on_install { behavior.hold_lock(), during = step(3) },
	},

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.before-the-lock", { content = "before" })
			niwa.brew.formula "hello"
			-- The file after the package is the barrier: it proves
			-- the run halted instead of cascading past the failure.
			niwa.file("~/.after-the-lock", { content = "made it" })
		]],

		-- 2 · the world is still healthy and nothing has landed
		run "niwa plan" { exit = 2, snapshot = "plan-before" },

		-- 3 · brew refuses because its lock is held
		run "niwa apply --yes" {
			exit = 1,
			deadline = "20s",
			snapshot = "brew-lock-report",
		},

		-- 4 · the run halted; the resource after the failure was not
		--     reached
		expect.file("~/.after-the-lock"):absent(),

		-- 5 · the behavior's step has passed; the world is healed
		run "niwa apply --yes" { snapshot = "healed-apply" },

		-- 6 · the healed run finished the work the wounded one left
		expect.file("~/.after-the-lock"):exists(),

		-- 7 · and a third apply changes nothing
		run "niwa apply --yes" { snapshot = "second-apply-is-a-no-op" },
	},
}
