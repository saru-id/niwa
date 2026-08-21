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

		-- src/modules.rs:resolve makes the same call, word for word,
		-- to pin a module checkout.
		entry {
			name = "head-commit",
			cite = "src/stamp.rs:config_commit",
			argv = { "-C", "{repo}", "rev-parse", "--short", "HEAD" },
			respond = { exit = 0, stdout = "1a2b3c4\n" },
		},

		-- Where a half-finished merge would leave its head. niwa asks
		-- git rather than guessing, because a worktree keeps it
		-- somewhere other than .git. The path below is never there,
		-- so the config reads as a checkout mid-nothing.
		entry {
			name = "merge-head-path",
			cite = "src/verbs/mod.rs:refuse_mid_merge",
			argv = { "-C", "{repo}", "rev-parse", "--git-path", "MERGE_HEAD" },
			respond = { exit = 0, stdout = ".git/MERGE_HEAD\n" },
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

		-- The installer's clone of the config repository. It answers
		-- for any URL, unlike the module clone above: the module
		-- clone is niwa reaching the network mid-apply, and this is
		-- the one fetch a person asked for by name on the command
		-- line. What it lays is the file the installer then tests for.
		entry {
			name = "clone-config",
			cite = "install.sh:98",
			argv = { "clone", "-q", "{url}", "{into}" },
			respond = {
				exit = 0,
				effect = {
					fs.write(
						"{into}/init.luau",
						"local niwa = require(\"@niwa\")\nniwa.file(\"~/.cloned\", { content = \"from the fleet\" })\n"
					),
				},
			},
		},

		entry {
			name = "checkout-config-ref",
			cite = "install.sh:99",
			argv = { "-C", "{repo}", "checkout", "-q", "{reference}" },
			respond = { exit = 0 },
		},
	},
}
