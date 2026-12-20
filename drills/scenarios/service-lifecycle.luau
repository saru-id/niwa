--!strict
-- A declared agent, from nothing to loaded to changed to undone. The
-- plist lands where launchd looks and carries the home spelled out,
-- because launchd expands nothing. The log directory is there before
-- launchd needs it.
--
-- The plist is owned the way a file is: change the declaration and it
-- is pending, apply and the agent reloads, undo and the definition
-- that stood before is back.
return scenario {
	name = "service-lifecycle",
	cites = { "C05-16", "C05-17" },
	base = "lived-in",
	only = "stub",

	retires = { "04.1", "04.2", "04.3", "04.4", "04.5", "04.6", "04.7", "04.8", "04.9" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.service {
				label    = "dev.drill.sync",
				program  = { "~/.local/bin/sync-notes", "--quiet" },
				interval = "15m",
				logs     = "~/.local/state/sync-notes/",
			}
		]],

		-- 2
		run "niwa apply --yes",

		-- 3 · where launchd looks
		expect.file("~/Library/LaunchAgents/dev.drill.sync.plist"):exists(),

		-- 4 · and launchd was told
		expect.calls("launchctl bootstrap"):count(1),

		-- 5 · the log directory is there before the job writes to it,
		--     and it is a directory: launchd opens the log inside it
		expect.file("~/.local/state/sync-notes"):dir(),

		-- 6 · the program path was expanded past the tilde
		expect.file("~/Library/LaunchAgents/dev.drill.sync.plist")
			:contains("~/.local/bin/sync-notes"),

		-- 7 · the machine matches the declaration
		run "niwa plan",

		-- 8 · the same job, on a different clock
		given.config [[
			local niwa = require("@niwa")
			niwa.service {
				label    = "dev.drill.sync",
				program  = { "~/.local/bin/sync-notes", "--quiet" },
				interval = "30m",
				logs     = "~/.local/state/sync-notes/",
			}
		]],

		-- 9 · drift in the plist is drift
		run "niwa plan" { exit = 2 },

		-- 10
		run "niwa apply --yes",

		-- 11, 12, 13 · the reload boots out, bootstraps and kickstarts
		expect.calls("launchctl bootout"):count(1),
		expect.calls("launchctl bootstrap"):count(2),
		expect.calls("launchctl kickstart"):count(1),

		-- 14
		run "niwa undo --yes",

		-- 15, 16 · the definition that stood before is back: fifteen
		--          minutes, in the seconds launchd counts, and the
		--          thirty the undo reversed are gone from the file
		expect.file("~/Library/LaunchAgents/dev.drill.sync.plist")
			:contains("<integer>900</integer>"),
		expect.file("~/Library/LaunchAgents/dev.drill.sync.plist")
			:lacks("<integer>1800</integer>"),
	},
}
