--!strict
-- A file copied from the config's own tree and one Dock preference go
-- from pending to applied. The plan after it is clean, and a second
-- apply that re-reads everything finds nothing to do. L1 holds that
-- second apply to having moved nothing.
return scenario {
	name = "a-source-file-and-a-preference-land",
	cites = { "C01-01", "C03-04", "C03-08", "C03-22", "C04-09", "C05-12", "C07-25", "C09-07" },
	base = "lived-in",
	only = "stub",

	retires = { "02.1", "02.2", "02.3", "02.4", "02.5", "02.6" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.zshrc", { source = "@self/files/zshrc" })
			niwa.dock { autohide = true }
		]],

		-- 2 · the source the file is copied from, beside the config
		sh [[mkdir -p "$HOME/.config/niwa/files" &&
			printf 'export EDITOR=nvim\n' >"$HOME/.config/niwa/files/zshrc"]],

		-- 3
		run "niwa apply --yes",

		-- 4, 5 · the preference key, and the journal in niwa's own state
		--        holding the step this apply took for it
		expect.file("~/Library/Preferences/com.apple.dock.plist"):contains("autohide"),
		expect.file("~/.local/state/niwa/journal.json"):contains([["identity": "defaults:com.apple.dock:autohide"]]),

		-- 6
		run "niwa plan",

		-- 7
		run "niwa apply --yes --verify",

		-- 8 · the file holds the source's bytes. It stands after the
		--     second apply because a hand step between the two would
		--     part the pair L1 reads.
		sh [[cmp -s "$HOME/.zshrc" "$HOME/.config/niwa/files/zshrc"]],
	},
}
