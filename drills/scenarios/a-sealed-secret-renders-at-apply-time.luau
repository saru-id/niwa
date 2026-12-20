--!strict
-- A value sealed into the repo. The plan knows the secret is
-- somewhere and draws the file without it; the apply is where the
-- value is read and written. Nothing in the repo, the journal, or the
-- screen ever carries the value itself, and the rendered file wears
-- the bits the declaration asked for.
return scenario {
	name = "a-sealed-secret-renders-at-apply-time",
	cites = { "C09-07", "C09-08", "C09-11", "C09-13" },
	base = "lived-in",
	only = "stub",

	retires = { "07.5", "07.6", "07.7", "07.8", "07.9" },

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

		-- 2 · the value goes in on the run's own input, never in an
		--     argument
		run "niwa add secret github-token" { stdin = [[hunter2]] },

		-- 3 · what lands in the repo is ciphertext
		expect.file("~/.config/niwa/secrets/github-token.age"):lacks("hunter2"),

		-- 4, 5 · the plan finds the secret and renders nothing
		run "niwa plan" { exit = 2 },
		expect.file("~/.netrc"):absent(),

		-- 6 · apply resolves it, and --verify re-reads the machine
		run "niwa apply --yes --verify",

		-- 7, 8 · the value landed, behind the bits it asked for
		expect.file("~/.netrc"):contains("password hunter2"),
		expect.file("~/.netrc"):mode("600"),

		-- 9, 10 · and it is nowhere it should not be
		expect.tree("~/.config/niwa"):lacks("hunter2"),
		expect.file("~/.local/state/niwa/journal.json"):lacks("hunter2"),
	},
}
