--!strict
-- Every invocation niwa makes of curl. An argv shape that is not here
-- fails the scenario that produced it.
--
-- No drill reaches the network, so every answer here is a fixture.
-- The one question this world answers two ways is whether a
-- repository is still there: the `gone` list names the URLs that are
-- not, and everything else is. Bytes are never served at all, which
-- is 22, the code curl gives for a URL it could not fetch.
return contract {
	tool = "curl",

	fixtures = {
		-- Repositories that answer 404. The whole URL is the word,
		-- because that is what niwa hands curl.
		gone = { "https://api.github.com/repos/dead/repo" },
		-- The one release this world serves, for every repository
		-- that has one. Which version it is only has to differ from
		-- what a lockfile pins.
		release = "9.9.9",
	},

	entries = {
		entry {
			name = "release-api",
			cite = "src/release.rs:latest_release",
			argv = { "-fsSL", "{url}" },
			respond = { exit = 0, stdout = [[{"tag_name":"v{release}","assets":[]}]] },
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
			respond = {
				{
					when = fixture_holds("gone", "{url}"),
					exit = 22,
					stderr = "curl: (22) The requested URL returned error: 404\n",
				},
				{ when = otherwise, exit = 0 },
			},
		},
	},
}
