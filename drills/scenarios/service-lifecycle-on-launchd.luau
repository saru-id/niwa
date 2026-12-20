--!strict
-- The lifecycle of a declared agent, read from launchd rather than
-- from the file niwa wrote.
--
-- The stub world proves niwa asks launchctl for the right things in
-- the right order. What it cannot prove is that launchd took them: a
-- plist in the right folder is a claim about a directory, and a job in
-- gui/501 is a claim about the operating system. Here the domain
-- itself is asked, and the clock it answers with is the clock the
-- declaration named.
--
-- The scenario needs a live login session, because gui/501 exists only
-- inside one. `drills doctor` reads that before any scenario runs, and
-- the image's recipe refuses to build a machine that does not log in.
--
-- The undos run twice on purpose. The first reverses a change and the
-- definition that stood before comes back; the second reverses the
-- creation, and what launchd holds goes with the file.
--
-- The agent declares no log directory, and that is the real world
-- showing through. The reload kickstarts the job, launchd runs it for
-- real, and a job with logs leaves two files behind that no undo is
-- meant to take back. The stub world proves the log directory is
-- there before launchd needs it, because there the job never runs.
return scenario {
	name = "service-lifecycle-on-launchd",
	cites = { "C05-16", "C05-17", "C05-18" },
	base = "lived-in",
	only = "real",

	steps = {
		-- 1 · the program the agent runs. launchd is handed a path,
		-- and on a real machine a path is a file that is there.
		sh [[mkdir -p "$HOME/.local/bin" &&
			printf '#!/bin/sh\nexit 0\n' >"$HOME/.local/bin/sync-notes" &&
			chmod +x "$HOME/.local/bin/sync-notes"]],

		-- 2
		given.config [[
			local niwa = require("@niwa")
			niwa.service {
				label    = "dev.drill.sync",
				program  = { "~/.local/bin/sync-notes", "--quiet" },
				interval = "15m",
			}
		]],

		-- 3
		run "niwa apply --yes",

		-- 4 · where launchd looks
		expect.file("~/Library/LaunchAgents/dev.drill.sync.plist"):exists(),

		-- 5 · and launchd took it. The domain is asked by the user
		--     id, because gui/501 is only this machine's spelling of
		--     the session the runner reached.
		sh [[launchctl print "gui/$(id -u)/dev.drill.sync" |
			grep -q "run interval = 900 seconds"]],

		-- 6
		expect.calls("launchctl bootstrap"):count(1),

		-- 7 · the same job, on a different clock
		given.config [[
			local niwa = require("@niwa")
			niwa.service {
				label    = "dev.drill.sync",
				program  = { "~/.local/bin/sync-notes", "--quiet" },
				interval = "30m",
			}
		]],

		-- 8 · drift in the plist is drift
		run "niwa plan" { exit = 2 },

		-- 9
		run "niwa apply --yes",

		-- 10, 11, 12 · the reload boots out, bootstraps and kickstarts
		expect.calls("launchctl bootout"):count(1),
		expect.calls("launchctl bootstrap"):count(2),
		expect.calls("launchctl kickstart"):count(1),

		-- 13 · the thirty minutes are in the file the reload handed over
		expect.file("~/Library/LaunchAgents/dev.drill.sync.plist")
			:contains("<integer>1800</integer>"),

		-- 14 · the undo reverses the change
		run "niwa undo --yes",

		-- 15 · and launchd is running the definition that stood before
		sh [[launchctl print "gui/$(id -u)/dev.drill.sync" |
			grep -q "run interval = 900 seconds"]],

		-- 16 · the undo of the creation
		run "niwa undo --yes",

		-- 17, 18 · the plist goes, and launchd lets the job go with it
		expect.file("~/Library/LaunchAgents/dev.drill.sync.plist"):absent(),
		sh [[! launchctl print "gui/$(id -u)/dev.drill.sync" >/dev/null 2>&1]],
	},
}
