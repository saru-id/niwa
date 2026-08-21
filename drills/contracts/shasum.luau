--!strict
-- Every invocation the installer makes of shasum. An argv shape that
-- is not here fails the scenario that produced it.
--
-- niwa hashes in process. The installer cannot: it is a shell script
-- with nothing preinstalled, and the checksum is what gates the
-- download before anything on the machine changes.
return contract {
	tool = "shasum",

	entries = {
		-- The download matches. What the two files hold does not
		-- decide that here: this entry does, and a scenario about a
		-- download that does not match is a scenario this world has
		-- no answer for yet.
		entry {
			name = "verify-release",
			cite = "install.sh:60",
			argv = { "-a", "256", "-c", "{list}", "--status" },
			respond = { exit = 0 },
		},
	},
}
