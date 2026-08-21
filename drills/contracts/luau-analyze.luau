--!strict
-- Every invocation niwa makes of luau-analyze. An argv shape that is
-- not here fails the scenario that produced it.
--
-- niwa hands the analyzer every Luau file in the config, sorted, and
-- reads its exit code. Exit 0 is a config the analyzer had nothing to
-- say about, which is what a drill's config is.
return contract {
	tool = "luau-analyze",

	entries = {
		entry {
			name = "check-config",
			cite = "src/verbs/check.rs:analyze",
			argv = { "{files...}" },
			types = { files = "any" },
			respond = { exit = 0 },
		},
	},
}
