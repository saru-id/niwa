--!strict
-- The design's own pattern: a declared service that runs niwa. The
-- watcher never applies anything, so this is the one thing on a
-- machine that converges unattended, and a person wrote it. The job is
-- the same single binary the person runs by hand, and it runs without
-- a terminal and without administrator rights.
return scenario {
	name = "unattended-converge-is-dogfood",
	cites = { "C08-15", "C11-02", "C13-01" },
	base = "lived-in",
	only = "stub",

	retires = { "04.18", "04.19" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.service {
				label    = "dev.drill.converge",
				program  = { "~/.local/bin/niwa", "apply", "--yes", "--no-privileged" },
				calendar = { hour = 3 },
				logs     = "~/.local/state/converge/",
			}
		]],

		-- 2
		run "niwa apply --yes",

		-- 3 · the job runs niwa itself, and no second binary
		expect.file("~/Library/LaunchAgents/dev.drill.converge.plist")
			:contains("~/.local/bin/niwa"),

		-- 4, 5 · unattended, and unprivileged
		expect.file("~/Library/LaunchAgents/dev.drill.converge.plist"):contains("--yes"),
		expect.file("~/Library/LaunchAgents/dev.drill.converge.plist")
			:contains("--no-privileged"),
	},
}
