--!strict
-- Every invocation niwa makes of curl. An argv shape that is not here
-- fails the scenario that produced it.
--
-- No drill reaches the network, so every answer here is a fixture.
-- This world answers two questions two ways. Whether a repository is
-- still there: the `gone` list names the URLs that are not, and
-- everything else is. And which release is the latest: the one this
-- world serves, or the one before it while a hand step's marker
-- stands in the remotes directory. The marker says upstream has not
-- published the newer release yet. Upstream is one for every machine
-- of a scenario, so the marker is too, and taking it away publishes
-- the newer release to all of them.
--
-- Each release this world serves is one asset per architecture and
-- one constant string of bytes, and the two releases' bytes differ.
-- niwa hashes what it downloaded and pins that digest, then downloads
-- again and refuses anything whose digest is not the pinned one, so a
-- release's bytes only have to be the same bytes every time. They are not a tarball: a release asset is a tarball or
-- a bare binary, and a contract's answer is text, which gzip is not.
return contract {
	tool = "curl",

	fixtures = {
		-- Repositories that answer 404. The whole URL is the word,
		-- because that is what niwa hands curl.
		gone = { "https://api.github.com/repos/dead/repo" },
		-- The newest release this world serves, for every repository
		-- that has one. Scenarios spell it and the one before it by
		-- number, so a lock reads as the release it pinned.
		release = "9.9.9",
		-- What the download lays. niwa reads the first two bytes to
		-- tell a tarball from a bare binary, and these are neither
		-- gzip's, so the asset lands as the binary itself.
		asset = "#!/bin/sh\nprintf 'the release binary of the drill world\\n'\n",
		-- The release before it, its assets' URLs, and their bytes.
		-- The bytes differ from the newer asset's, so a pin that
		-- moves moves its digest, and a binary says which release it
		-- came from.
		previous = "9.9.8",
		previous_assets = {
			"https://drills.invalid/v9.9.8/fd-aarch64-apple-darwin",
			"https://drills.invalid/v9.9.8/fd-x86_64-apple-darwin",
		},
		previous_asset = "#!/bin/sh\nprintf 'the drill world one release back\\n'\n",
		-- What the installer's two downloads lay. Neither is read as
		-- bytes by anything: shasum decides whether they match and
		-- tar decides what comes out of the archive, and both answer
		-- from their own contracts.
		tarball = "the release archive of the drill world\n",
		checksum = "the checksum of the release archive of the drill world\n",
	},

	entries = {
		-- The asset niwa picks is the first whose name reads as this
		-- machine, so the release offers one for each architecture the
		-- drills can run on.
		entry {
			name = "release-api",
			cite = "src/release.rs:latest_release",
			argv = { "-fsSL", "{url}" },
			respond = {
				{
					when = laid("{remotes}/.drill-previous-release"),
					exit = 0,
					stdout = [[{"tag_name":"v{previous}","assets":[{"name":"fd-v{previous}-aarch64-apple-darwin","browser_download_url":"https://drills.invalid/v9.9.8/fd-aarch64-apple-darwin"},{"name":"fd-v{previous}-x86_64-apple-darwin","browser_download_url":"https://drills.invalid/v9.9.8/fd-x86_64-apple-darwin"}]}]],
				},
				{
					when = otherwise,
					exit = 0,
					stdout = [[{"tag_name":"v{release}","assets":[{"name":"fd-v{release}-aarch64-apple-darwin","browser_download_url":"https://drills.invalid/fd-aarch64-apple-darwin"},{"name":"fd-v{release}-x86_64-apple-darwin","browser_download_url":"https://drills.invalid/fd-x86_64-apple-darwin"}]}]],
				},
			},
		},

		-- The bytes follow the URL niwa asked for, so an asset of the
		-- release before is that release's bytes whenever it is
		-- fetched.
		entry {
			name = "download-asset",
			cite = "src/release.rs:download",
			argv = { "-fsSL", "--output", "{path}", "{url}" },
			respond = {
				{
					when = fixture_holds("previous_assets", "{url}"),
					exit = 0,
					effect = { fs.write("{path}", "{previous_asset}") },
				},
				{ when = otherwise, exit = 0, effect = { fs.write("{path}", "{asset}") } },
			},
		},

		-- The installer's two fetches. They are separate entries
		-- rather than one with a placeholder because the seconds are
		-- the whole difference: five minutes for an archive, one for
		-- the line of text beside it.
		entry {
			name = "installer-archive",
			cite = "install.sh:53",
			argv = { "-fsSL", "--max-time", "300", "{url}", "-o", "{path}" },
			respond = { exit = 0, effect = { fs.write("{path}", "{tarball}") } },
		},

		entry {
			name = "installer-checksum",
			cite = "install.sh:55",
			argv = { "-fsSL", "--max-time", "60", "{url}", "-o", "{path}" },
			respond = { exit = 0, effect = { fs.write("{path}", "{checksum}") } },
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
