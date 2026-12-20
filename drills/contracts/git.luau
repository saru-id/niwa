--!strict
-- Every invocation niwa makes of git. An argv shape that is not here
-- fails the scenario that produced it.
--
-- Each one is answered by the machine's own git. A config repository
-- is files, and the stub world reads it with the program the real
-- world uses, so a dirty tree, a commit count and a clone are git's
-- own answers. The environment below does five things. The
-- developer's global and system config are never read. Every
-- transport but a local file is refused: a local path and a file://
-- URL are allowed, and https, ssh and the rest fail in git's own
-- words. A call from the machine's root or under it looks for a
-- repository no higher than the root. https://github.com/ is
-- rewritten to the remotes directory, which every machine of one
-- scenario shares, so a repository exists upstream when a hand step
-- laid it there, and any other https URL is refused. The dates and the identity are pinned, so a commit
-- of the same bytes has the same hash on every run.
--
-- A hand step reaches the same git by the name `git`, with any argv,
-- and so does every call of a niwa the hand step starts. None of this
-- holds a hand step back: it can clone any local path, set its own
-- protocol.<name>.allow on git's command line, or export a GIT_*
-- variable this file does not set. A scenario file is reviewed code.
return contract {
	tool = "git",

	forward = {
		program = "/usr/bin/git",
		env = {
			GIT_CONFIG_NOSYSTEM = "1",
			GIT_CONFIG_GLOBAL = "/dev/null",
			GIT_TERMINAL_PROMPT = "0",
			-- A machine's root stands on its scenario's ground, a
			-- temporary directory that may sit inside somebody's
			-- repository. git never climbs into a ceiling, and it
			-- always reads the directory a call stands in, so the
			-- ceiling is the root's parent, which is the ground. A
			-- call from the root or below it reads no higher than the
			-- root, and one from the remotes beside it no higher than
			-- the remotes, so one in no repository fails rather than
			-- answering for one outside. git resolves the ceiling's
			-- links and its `..` before it compares, so how the root
			-- is spelled does not matter.
			GIT_CEILING_DIRECTORIES = "{root}/..",
			GIT_AUTHOR_DATE = "2026-01-01T00:00:00+0000",
			GIT_COMMITTER_DATE = "2026-01-01T00:00:00+0000",
			-- git reads these pairs as config given on its own command
			-- line. They are numbered from zero, and the count must
			-- match: git refuses a missing pair.
			GIT_CONFIG_COUNT = "9",
			GIT_CONFIG_KEY_0 = "protocol.allow",
			GIT_CONFIG_VALUE_0 = "never",
			GIT_CONFIG_KEY_1 = "protocol.file.allow",
			GIT_CONFIG_VALUE_1 = "always",
			GIT_CONFIG_KEY_2 = "user.name",
			GIT_CONFIG_VALUE_2 = "drill",
			GIT_CONFIG_KEY_3 = "user.email",
			GIT_CONFIG_VALUE_3 = "drill@niwa.invalid",
			GIT_CONFIG_KEY_4 = "commit.gpgsign",
			GIT_CONFIG_VALUE_4 = "false",
			GIT_CONFIG_KEY_5 = "tag.gpgsign",
			GIT_CONFIG_VALUE_5 = "false",
			GIT_CONFIG_KEY_6 = "init.defaultBranch",
			GIT_CONFIG_VALUE_6 = "main",
			GIT_CONFIG_KEY_7 = "init.defaultObjectFormat",
			GIT_CONFIG_VALUE_7 = "sha1",
			-- A file URL and not a bare path: git ignores --depth on a
			-- bare path and says so on stderr, and niwa's module clone
			-- asks for a depth.
			GIT_CONFIG_KEY_8 = "url.file://{remotes}/.insteadOf",
			GIT_CONFIG_VALUE_8 = "https://github.com/",
		},
	},

	entries = {
		entry {
			name = "tree-status",
			cite = "src/stamp.rs:tree_status",
			argv = { "-C", "{repo}", "status", "--porcelain", "--", ".", ":(exclude)state" },
			forwarded = true,
		},

		-- src/modules.rs:resolve makes the same call, word for word,
		-- to pin a module checkout.
		entry {
			name = "head-commit",
			cite = "src/stamp.rs:config_commit",
			argv = { "-C", "{repo}", "rev-parse", "--short", "HEAD" },
			forwarded = true,
		},

		-- Where a half-finished merge would leave its head. niwa asks
		-- git rather than guessing, because a worktree keeps it
		-- somewhere other than .git.
		entry {
			name = "merge-head-path",
			cite = "src/verbs/mod.rs:refuse_mid_merge",
			argv = { "-C", "{repo}", "rev-parse", "--git-path", "MERGE_HEAD" },
			forwarded = true,
		},

		entry {
			name = "commits-behind",
			cite = "src/stamp.rs:behind",
			argv = { "-C", "{repo}", "rev-list", "--count", "{range}" },
			forwarded = true,
		},

		entry {
			name = "clone-module",
			cite = "src/modules.rs:resolve",
			argv = { "clone", "--quiet", "--depth", "1", "--branch", "{reference}", "{url}", "{into}" },
			forwarded = true,
		},

		entry {
			name = "init-config",
			cite = "src/verbs/init.rs:init",
			argv = { "-C", "{repo}", "init", "-q", "-b", "main" },
			forwarded = true,
		},

		-- The installer's clone of the config repository: the one
		-- fetch a person asked for by name on the command line.
		entry {
			name = "clone-config",
			cite = "install.sh:98",
			argv = { "clone", "-q", "{url}", "{into}" },
			forwarded = true,
		},

		entry {
			name = "checkout-config-ref",
			cite = "install.sh:99",
			argv = { "-C", "{repo}", "checkout", "-q", "{reference}" },
			forwarded = true,
		},
	},
}
