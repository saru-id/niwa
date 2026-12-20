--!strict
-- A hand edit on a rendered file is unknown bytes, so the next apply
-- protects it and `--force` is the asking. What --force displaces is
-- archived, and the archive of a secret-bearing file is itself
-- sealed: neither the hand edit nor the secret's own value is
-- readable anywhere under the archive, and undo still gives the hand
-- edit back.
return scenario {
	name = "the-archive-of-a-sealed-file-is-sealed",
	cites = { "C07-14", "C09-01", "C09-02", "C09-11" },
	base = "lived-in",
	only = "stub",

	retires = { "07.10", "07.11", "07.12", "07.13", "07.14", "07.14a" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			local token = niwa.secret("github-token")
			niwa.file("~/.netrc", {
				content = niwa.render("machine api.github.com login me password {token}",
				                      { token = token }),
				mode = "600",
			})
		]],

		-- 2, 3
		run "niwa add secret github-token" { stdin = [[hunter2]] },
		run "niwa apply --yes",

		-- 4 · bytes niwa never wrote
		sh [[printf 'machine api.github.com login me password my-hand-edit\n' >$HOME/.netrc]],

		-- 5, 6 · which the next apply leaves alone
		run "niwa apply --yes",
		expect.file("~/.netrc"):contains("my-hand-edit"),

		-- 7, 8 · until it is asked outright
		run "niwa apply --yes --force",
		expect.file("~/.netrc"):contains("password hunter2"),

		-- 9, 10 · the displaced bytes were archived, and sealed
		expect.tree("~/.local/state/niwa/archive"):lacks("my-hand-edit"),
		expect.tree("~/.local/state/niwa/archive/file:~_s.netrc"):holds("age-encryption"),

		-- 11, 12 · undo opens the archive and gives the edit back
		run "niwa undo --yes",
		expect.file("~/.netrc"):contains("my-hand-edit"),

		-- 13 · and what undo displaced was sealed in its turn
		expect.tree("~/.local/state/niwa/archive"):lacks("hunter2"),
	},
}
