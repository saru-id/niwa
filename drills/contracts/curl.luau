--!strict
-- Every invocation niwa makes of curl. An argv shape that is not here
-- fails the scenario that produced it.
--
-- No drill reaches the network. Every entry answers 22, which is the
-- code curl gives for a URL it could not fetch, so a scenario that
-- would have gone out reads as a machine with no way out.
return contract {
	tool = "curl",

	entries = {
		entry {
			name = "release-api",
			cite = "src/release.rs:latest_release",
			argv = { "-fsSL", "{url}" },
			respond = { exit = 22, stderr = "curl: (22) the drill world has no network\n" },
		},

		entry {
			name = "download-asset",
			cite = "src/release.rs:download",
			argv = { "-fsSL", "--output", "{path}", "{url}" },
			respond = { exit = 22, stderr = "curl: (22) the drill world has no network\n" },
		},

		entry {
			name = "repository-is-alive",
			cite = "src/upstream.rs:ask_github",
			argv = { "-fsSL", "--max-time", "30", "-o", "/dev/null", "{url}" },
			respond = { exit = 22, stderr = "curl: (22) the drill world has no network\n" },
		},
	},
}
