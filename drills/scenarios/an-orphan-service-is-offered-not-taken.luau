--!strict
-- The declaration goes out of the config, and the job stays on the
-- machine until a person says otherwise. `pull` offers the removal one
-- item at a time: skipping it leaves the agent loaded and the plist
-- where it was, and accepting it boots the job out and takes the plist
-- with it.
return scenario {
	name = "an-orphan-service-is-offered-not-taken",
	cites = { "C05-18" },
	base = "lived-in",
	only = "stub",

	retires = { "04.20", "04.21" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.service {
				label    = "dev.drill.converge",
				program  = { "~/.local/bin/niwa", "apply", "--yes" },
				calendar = { hour = 3 },
				logs     = "~/.local/state/converge/",
			}
		]],

		-- 2, 3
		run "niwa apply --yes",
		expect.file("~/Library/LaunchAgents/dev.drill.converge.plist"):exists(),

		-- 4 · the declaration goes out of the config
		given.config [[
			local niwa = require("@niwa")
		]],

		-- 5 · which is an offer, not a removal
		run "niwa pull" {
			tty = {
				expect "service:dev.drill.converge is no longer declared · accepting removes it",
				expect "[a]pply  [e]dit  [n]ever  [s]kip ",
				send "s",
			},
		},

		-- 6, 7 · so the job is still loaded and its plist still there
		expect.calls("launchctl bootout"):count(0),
		expect.file("~/Library/LaunchAgents/dev.drill.converge.plist"):exists(),

		-- 8 · and now a person accepts it
		run "niwa pull" {
			tty = {
				expect "service:dev.drill.converge is no longer declared · accepting removes it",
				expect "[a]pply  [e]dit  [n]ever  [s]kip ",
				send "a",
			},
		},

		-- 9, 10 · the job is booted out and the plist left launchd's
		--         own folder
		expect.calls("launchctl bootout"):count(1),
		expect.file("~/Library/LaunchAgents/dev.drill.converge.plist"):absent(),
	},
}
