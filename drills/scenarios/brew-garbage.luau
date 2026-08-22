--!strict
-- brew says it worked and leaves nothing behind. niwa reads the
-- receipt on disk rather than the tool's exit code, so the package
-- fails anyway and the failure answers the four questions with the
-- tool's own noise on the last lines.
return scenario {
	name = "brew-garbage",
	cites = { "C07-15", "C12-10" },
	base = "lived-in",
	only = "stub",

	wounds = stub {
		brew = on_install { behavior.garbage(), during = step(2) },
	},

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.before-the-noise", { content = "before" })
			niwa.brew.formula "hello"
			-- The barrier: a tool that lied about succeeding must not
			-- carry the run past the package it did not install.
			niwa.file("~/.after-the-noise", { content = "made it" })
		]],

		-- 2 · brew exits zero, prints noise, and lays no receipt
		run "niwa apply --yes" { exit = 1, snapshot = "brew-garbage-report" },

		-- 3 · the exit code bought the tool nothing
		expect.file("~/.after-the-noise"):absent(),

		-- 4 · the behavior's step has passed; the world is healed
		run "niwa apply --yes" { snapshot = "healed-apply" },

		-- 5 · the healed run finished the work the noisy one left
		expect.file("~/.after-the-noise"):exists(),
	},
}
