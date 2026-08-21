--!strict
-- The `d` answer and `plan --diff` are one renderer.
-- Both screens must answer the same four needles: the file's group
-- rule, then the three diff lines. If the walk ever grew a diff of
-- its own, one of them would go unanswered.
-- No expect demands that the two diff blocks match byte for byte.
-- The snapshots below hold that, and a reviewer reads them when the
-- renderer changes.
return scenario {
	name = "interactive-diff",
	cites = { "C07-03" },
	base = "lived-in",
	only = "stub",

	steps = {
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.zshrc", { content = "export EDITOR=nvim\nalias ll=eza -l\n" })
		]],
		run "niwa apply --yes",

		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.zshrc", { content = "export EDITOR=hx\nalias ll=eza -l\n" })
		]],
		run "niwa plan --diff" {
			exit = 2,
			tty = {
				expect " ~/.zshrc ──────────────────────────",
				expect "- export EDITOR=nvim",
				expect "+ export EDITOR=hx",
				expect "  alias ll=eza -l",
			},
			snapshot = "plan-diff",
		},
		run "niwa apply --interactive" {
			tty = {
				expect "file:~/.zshrc · [y]es [s]kip [d]iff [a]ll [q]uit ",
				send "d",
				expect " ~/.zshrc ──────────────────────────",
				expect "- export EDITOR=nvim",
				expect "+ export EDITOR=hx",
				expect "  alias ll=eza -l",
				expect "file:~/.zshrc · [y]es [s]kip [d]iff [a]ll [q]uit ",
				send "y",
			},
			snapshot = "the-d-answer",
		},
		expect.file("~/.zshrc"):exists(),
	},
}
