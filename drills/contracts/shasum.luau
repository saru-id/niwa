--!strict
-- Every invocation the installer makes of shasum. An argv shape that
-- is not here fails the scenario that produced it.
--
-- niwa hashes in process. The installer cannot: it is a shell script
-- with nothing preinstalled, and the checksum is what gates the
-- download before anything on the machine changes.
return contract {
	tool = "shasum",

	fixtures = {
		-- The checksum lists of a release whose archive was tampered
		-- with. The installer names the list after the version and
		-- the architecture, so a scenario reaches this one by asking
		-- for version 6.6.6, and no other version does.
		tampered = { "niwa-6.6.6-macos-arm64.tar.gz.sha256" },
	},

	entries = {
		-- Whether the download matches. What the two files hold does
		-- not decide that here: the list's name does. With --status
		-- shasum prints nothing either way and answers by its exit.
		entry {
			name = "verify-release",
			cite = "install.sh:60",
			argv = { "-a", "256", "-c", "{list}", "--status" },
			respond = {
				{ when = fixture_holds("tampered", "{list}"), exit = 1 },
				{ when = otherwise, exit = 0 },
			},
		},
	},
}
