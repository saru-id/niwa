--!strict
-- Every invocation niwa makes of osascript. An argv shape that is not
-- here fails the scenario that produced it.
return contract {
	tool = "osascript",

	entries = {
		-- A notification is a courtesy, and the drill world has no
		-- screen to put one on. The script is one word because niwa
		-- builds the whole AppleScript before it hands it over, so it
		-- goes on the machine as a file instead: a call ledger holds
		-- the words of an invocation and a pattern cannot spell one
		-- with spaces in it.
		--
		-- The file holds the last notification a run posted. Nothing
		-- niwa does posts two in one run without the first being the
		-- one a scenario came to read, and a machine that posted none
		-- has no file at all.
		entry {
			name = "post-notification",
			cite = "src/verbs/check.rs:post_notification",
			argv = { "-e", "{script}" },
			respond = {
				exit = 0,
				effect = { fs.write("{home}/.notifications", "{script}\n") },
			},
		},
	},
}
