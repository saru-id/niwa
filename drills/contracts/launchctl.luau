--!strict
-- Every invocation niwa makes of launchctl. An argv shape that is not
-- here fails the scenario that produced it.
--
-- The drill world loads nothing. Each entry answers 0, which is what
-- launchd says when it took the request.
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

		-- doctor asks whether the watcher is loaded. Nothing is
		-- loaded in the drill world, and 113 is what launchd answers
		-- for a target it does not hold.
		entry {
			name = "print-target",
			cite = "src/verbs/doctor.rs:doctor",
			argv = { "print", "{target}" },
			respond = { exit = 113, stderr = "Could not find service in domain\n" },
		},
	},
}
