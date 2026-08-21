--!strict
-- Two hundred resources applied with no terminal. Progress on a piped
-- run is one plain line at a time, carrying the position and the
-- elapsed time, and no control code reaches the output at all.
--
-- The screen here is two hundred lines, each with a clock in it, so no
-- snapshot can hold it. What the run must show and what it must not
-- are named instead.
return scenario {
	name = "piped-progress-is-plain-lines",
	cites = { "C07-23", "C12-05", "C12-07" },
	base = "lived-in",

	retires = { "14.1", "14.2", "14.2b" },
	-- The timed pair is one measurement, and this tier cannot make
	-- it. A wall-clock budget is only true against a real machine,
	-- and `--world real` refuses. Drill 14 keeps running for them.
	residue = {
		{
			check = "14.3",
			rows = { "C07-06", "X-05" },
			why = "the converged apply is the run the budget is measured over",
		},
		{
			check = "14.4",
			rows = { "C07-06", "X-05" },
			why = "a wall-clock budget is true against a real machine only",
		},
		{
			check = "14.5",
			rows = { "C07-06", "X-05" },
			why = "the converged plan is the run the budget is measured over",
		},
		{
			check = "14.6",
			rows = { "C07-06", "X-05" },
			why = "a wall-clock budget is true against a real machine only",
		},
	},

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			for held = 1, 200 do
				niwa.file(`~/.bench-{held}`, { content = `resource {held}` })
			end
		]],

		-- 2 · the position, the elapsed time, and no escape code
		run "niwa apply --yes" {
			tty = false,
			contains = { " of 200 · " },
			lacks = { "\27" },
		},

		-- 3 · the two hundredth landed
		expect.file("~/.bench-200"):exists(),
	},
}
