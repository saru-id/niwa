--!strict
-- Every invocation niwa makes of git. An argv shape that is not here
-- fails the scenario that produced it.
--
-- The config repo answers as a clean checkout at one fixed commit, so
-- a stamp reads the same on every run. A remote clone is refused: no
-- drill reaches the network.
return contract {
	tool = "git",

	entries = {
		entry {
			name = "tree-status",
			cite = "src/stamp.rs:tree_status",
			argv = { "-C", "{repo}", "status", "--porcelain", "--", ".", ":(exclude)state" },
			respond = { exit = 0, stdout = "" },
		},

		entry {
			name = "head-commit",
			cite = "src/stamp.rs:config_commit",
			argv = { "-C", "{repo}", "rev-parse", "--short", "HEAD" },
			respond = { exit = 0, stdout = "1a2b3c4\n" },
		},

		entry {
			name = "commits-behind",
			cite = "src/stamp.rs:behind",
			argv = { "-C", "{repo}", "rev-list", "--count", "{range}" },
			respond = { exit = 0, stdout = "0\n" },
		},

		entry {
			name = "clone-module",
			cite = "src/modules.rs:resolve",
			argv = { "clone", "--quiet", "--depth", "1", "--branch", "{reference}", "{url}", "{into}" },
			respond = { exit = 128, stderr = "fatal: the drill world has no network\n" },
		},

		entry {
			name = "init-config",
			cite = "src/verbs/init.rs:init",
			argv = { "-C", "{repo}", "init", "-q", "-b", "main" },
			respond = { exit = 0 },
		},
	},
}
