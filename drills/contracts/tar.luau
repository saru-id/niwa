--!strict
-- Every invocation niwa and its installer make of tar. An argv shape
-- that is not here fails the scenario that produced it.
return contract {
	tool = "tar",

	fixtures = {
		-- What the installer's archive holds. The installer chmods it
		-- and moves it into ~/.local/bin, and the walk that follows a
		-- config runs it, so it is a script that answers.
		release = "#!/bin/sh\nprintf 'the release binary of the drill world\\n'\n",
	},

	entries = {
		-- niwa unpacks a release asset it downloaded. curl refuses
		-- every download in the drill world, so nothing reaches this
		-- entry; it is here because the call is real.
		entry {
			name = "unpack-asset",
			cite = "src/release.rs:extract_binary",
			argv = { "-xzf", "{archive}", "-C", "{into}" },
			respond = { exit = 0 },
		},

		-- The installer takes one named member out of the release
		-- archive, and that member is the binary it goes on to
		-- install. This entry is what lays it.
		entry {
			name = "unpack-release",
			cite = "install.sh:63",
			argv = { "-xzf", "{archive}", "-C", "{into}", "niwa" },
			respond = { exit = 0, effect = { fs.write("{into}/niwa", "{release}") } },
		},
	},
}
