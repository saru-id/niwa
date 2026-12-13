--!strict
-- Every invocation niwa makes of launchctl. An argv shape that is not
-- here fails the scenario that produced it.
--
-- The drill world takes every request. Each entry that makes one
-- answers 0, which is what launchd says when it took one. `print`
-- answers for what those requests left standing.
return contract {
	tool = "launchctl",

	entries = {
		entry {
			name = "bootstrap-agent",
			cite = "src/services.rs:bootstrap",
			argv = { "bootstrap", "{domain}", "{plist}" },
			respond = { exit = 0 },
		},

		entry {
			name = "bootout-agent",
			cite = "src/services.rs:bootout",
			argv = { "bootout", "{target}" },
			respond = { exit = 0 },
		},

		entry {
			name = "kickstart-agent",
			cite = "src/services.rs:bootstrap",
			argv = { "kickstart", "-k", "{target}" },
			respond = { exit = 0 },
		},

		-- doctor asks whether the watcher is loaded, and it asks about
		-- no other target. niwa bootstraps the watcher right after it
		-- writes the watcher's plist, and boots it out right before it
		-- deletes the plist. The drill world takes every bootstrap, so
		-- the watcher is loaded while its plist stands, and launchd
		-- answers 0 for a target it holds. doctor reads only that
		-- code. Without the plist the answer is 113, which is what
		-- launchd says of a target it does not hold. A plist a hand
		-- step lays reads as loaded too.
		entry {
			name = "print-target",
			cite = "src/verbs/doctor.rs:doctor",
			argv = { "print", "{target}" },
			respond = {
				{ when = laid("{home}/Library/LaunchAgents/rs.niwa.watcher.plist"), exit = 0 },
				{
					when = otherwise,
					exit = 113,
					stderr = "Could not find service in domain\n",
				},
			},
		},
	},
}
