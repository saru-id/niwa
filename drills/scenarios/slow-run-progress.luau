--!strict
-- A run long enough to need a progress line. The line says where the
-- run is, how long it has taken, what is left once there is enough to
-- estimate from, and how many checklist items are still open.
--
-- The assertions are turns on the terminal, not a snapshot. The
-- progress line redraws itself, so only its last state ever stood on
-- the screen and a snapshot would hold none of the lines in between.
return scenario {
	name = "slow-run-progress",
	cites = { "C07-23" },
	base = "lived-in",
	only = "stub",

	wounds = stub {
		-- Formulae and casks are two invocations, so the run settles
		-- in two steps and the estimate has something to divide.
		brew = on_install { behavior.slow("2800ms"), during = step(2) },
	},

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.brew.formula { "hello", "goodbye" }
			niwa.brew.cask { "editor", "browser" }
			niwa.manual { "Point the domain at the new box" }
		]],

		-- 2 · four packages, all of them slow, and one checklist
		--     item that no run can settle
		run "niwa apply --yes" {
			deadline = "30s",
			tty = {
				expect "1 of 4",
				-- Three settled and five seconds gone is when an
				-- estimate stops being noise wearing a number, and
				-- the fourth settle ends the run. So the third tick
				-- is the only one that can carry an estimate, and
				-- these words sit on that line. A bare `~` would
				-- pass on any line that happened to hold one.
				expect "3 of 4",
				expect "· ~",
				expect "left · checklist: 1 items open",
			},
		},
	},
}
