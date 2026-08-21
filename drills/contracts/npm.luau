--!strict
-- Every invocation niwa makes of npm. An argv shape that is not here
-- fails the scenario that produced it.
--
-- niwa asks once where the global tree is and then reads that tree
-- rather than asking npm what is in it. So the tree here is a real
-- directory on the machine, and the entries below lay and remove the
-- one file niwa looks for: the package's own `package.json`. A scoped
-- name nests, and the effect's path nests with it.
--
-- `npm root -g` answers with the `lib/node_modules` inside the prefix,
-- never the prefix itself. A shorter answer here would let niwa read
-- a tree no real npm would hand it.
return contract {
	tool = "npm",

	entries = {
		entry {
			name = "global-root",
			cite = "src/npm.rs:root",
			argv = { "root", "-g" },
			respond = { exit = 0, stdout = "{home}/.npm-global/lib/node_modules\n" },
		},

		entry {
			name = "install-global",
			cite = "src/npm.rs:install",
			argv = { "install", "-g", "{packages...}" },
			types = { packages = "name" },
			each = "packages",
			item = {
				{
					when = otherwise,
					effect = {
						fs.write("{home}/.npm-global/lib/node_modules/{item}/package.json", [[{"version":"1.0.0"}]]),
					},
				},
			},
			exit = { ok = 0, any_failed = 1 },
		},

		-- A scoped package is a directory inside its scope's own
		-- directory, and npm takes the scope with it. The split is how
		-- the scope is named: `{item}` is `@biomejs` for
		-- `@biomejs/biome`, and the whole word for a package with no
		-- scope. No config the drills carry names two packages in one
		-- scope.
		entry {
			name = "uninstall-global",
			cite = "src/npm.rs:uninstall",
			argv = { "uninstall", "-g", "{package}" },
			types = { package = "name" },
			each = "package",
			split = "/",
			item = {
				{
					when = otherwise,
					effect = { fs.remove("{home}/.npm-global/lib/node_modules/{item}") },
				},
			},
			exit = { ok = 0, any_failed = 1 },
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
