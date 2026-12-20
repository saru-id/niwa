--!strict
-- Every invocation niwa makes of mise. An argv shape that is not here
-- fails the scenario that produced it.
--
-- A real install writes under mise's own installs directory, and niwa
-- reads that directory rather than mise's exit code. So the entries
-- here lay it and take it away again. A request is `tool@version`,
-- which is two facts about one word, so the entries split it.
--
-- `unuse` takes the tool out of the global config and leaves the
-- downloaded versions where they are, which is what the real mise
-- does and what `src/mise.rs` names as an accepted asymmetry. The
-- residue is niwa's own choice of `unuse` over `uninstall`, so the
-- world shows it rather than tidying it away, and L2 carves it out
-- under C09-04.
return contract {
	tool = "mise",

	entries = {
		entry {
			name = "use-global",
			cite = "src/mise.rs:install",
			argv = { "use", "--global", "{requests...}" },
			types = { requests = "name" },
			each = "requests",
			split = "@",
			item = {
				{
					when = otherwise,
					effect = {
						fs.write("{home}/.local/share/mise/installs/{item}/{item_tail}/bin/{item}", ""),
					},
				},
			},
			exit = { ok = 0, any_failed = 1 },
		},

		entry {
			name = "unuse-global",
			cite = "src/mise.rs:unuse",
			argv = { "unuse", "--global", "{tool}" },
			types = { tool = "name" },
			respond = { exit = 0 },
		},

		-- The one version the drill world serves, so a lockfile
		-- resolves the same on every run.
		entry {
			name = "latest-version",
			cite = "src/mise.rs:latest",
			argv = { "latest", "{request}" },
			respond = { exit = 0, stdout = "1.0.0\n" },
		},
	},
}
