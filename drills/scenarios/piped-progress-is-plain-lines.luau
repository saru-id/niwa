--!strict
-- Two hundred resources applied with no terminal. Progress on a piped
-- run is one plain line at a time, carrying the position and the
-- elapsed time, and each file holds the word its declaration
-- interpolated into it.
--
-- The screen here is two hundred lines, each with a clock in it, so no
-- snapshot can hold it. What the run must show and what it must not
-- are named instead.
return scenario {
	name = "piped-progress-is-plain-lines",
	cites = { "C06-01", "C07-23", "C12-05", "C12-07" },
	base = "lived-in",
	only = "stub",

	retires = { "14.1", "14.2" },
	-- What this tier cannot make. A wall-clock budget is true against
	-- a real machine only, and `--world real` refuses. The escape-code
	-- half cannot fail here, because every machine in this tier sets
	-- NO_COLOR. Drill 14 keeps running for all five.
	residue = {
		{
			check = "14.2b",
			rows = { "C12-05" },
			why = "every machine here sets NO_COLOR, so the lacks needle below cannot fail; test:piped_output_carries_no_escape_codes_and_no_marks is what holds the terminal path",
		},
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

		-- 2 · the position and the elapsed time. The lacks needle
		-- guards the piped path and nothing more. This machine sets
		-- NO_COLOR, so a terminal run here would print no escape code
		-- either.
		run "niwa apply --yes" {
			tty = false,
			contains = { " of 200 · " },
			lacks = { "\27" },
		},

		-- 3 · the two hundredth landed
		expect.file("~/.bench-200"):exists(),

		-- 4 · holding the word the config interpolated into its content
		expect.file("~/.bench-200"):contains("resource 200"),
	},
}
