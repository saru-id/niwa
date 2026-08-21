--!strict
-- Every invocation niwa makes of npm. An argv shape that is not here
-- fails the scenario that produced it.
--
-- niwa reads the global prefix and looks for a package directory
-- under it. The prefix below names a directory that is not there, so
-- every package reads as absent and no entry has to lay one.
return contract {
	tool = "npm",

	entries = {
		entry {
			name = "global-root",
			cite = "src/npm.rs:root",
			argv = { "root", "-g" },
			respond = { exit = 0, stdout = "/opt/drill/lib/node_modules\n" },
		},

		entry {
			name = "install-global",
			cite = "src/npm.rs:install",
			argv = { "install", "-g", "{packages...}" },
			respond = { exit = 0 },
		},

		entry {
			name = "uninstall-global",
			cite = "src/npm.rs:uninstall",
			argv = { "uninstall", "-g", "{package}" },
			respond = { exit = 0 },
		},

		-- Does the registry still know this package? Exit 0 is yes,
		-- and the drill world keeps every declared package alive so
		-- nothing reads as gone upstream by accident.
		entry {
			name = "view-version",
			cite = "src/npm.rs:exists_upstream",
			argv = { "view", "{package}", "version" },
			respond = { exit = 0, stdout = "1.0.0\n" },
		},
	},
}
