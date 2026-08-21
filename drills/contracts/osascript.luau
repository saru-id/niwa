--!strict
-- Every invocation niwa makes of osascript. An argv shape that is not
-- here fails the scenario that produced it.
return contract {
	tool = "osascript",

	entries = {
		-- A notification is a courtesy, and the drill world has no
		-- screen to put one on. The script is one word because niwa
		-- builds the whole AppleScript before it hands it over.
		entry {
			name = "post-notification",
			cite = "src/verbs/check.rs:post_notification",
			argv = { "-e", "{script}" },
			respond = { exit = 0 },
		},
	},
}
