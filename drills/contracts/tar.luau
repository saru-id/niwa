--!strict
-- Every invocation niwa and its installer make of tar. An argv shape
-- that is not here fails the scenario that produced it.
return contract {
	tool = "tar",

	fixtures = {
		-- What the installer's archive holds. The installer chmods it
		-- and moves it into ~/.local/bin, and the walk that follows a
		-- config runs it. So it records how it was called: the
		-- arguments, and whether its stdin is a terminal. The line goes
		-- to stdout, where the installer's own screen shows it, and to
		-- the end of $TMPDIR/walk, where it stays even when the
		-- installer hides the screen. That file is outside the home,
		-- so no law reads it.
		release = "#!/bin/sh\nstate='not a tty'\n[ -t 0 ] && state='a tty'\nprintf 'niwa %s · stdin is %s\\n' \"$*\" \"$state\" | tee -a \"$TMPDIR/walk\"\n",
	},

	entries = {
		-- niwa untars a release asset when the bytes it downloaded are
		-- a gzip tarball. The drill world's asset is a bare binary,
		-- not gzip, so niwa lays it straight and nothing reaches this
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
