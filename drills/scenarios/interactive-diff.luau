--!strict
-- The `d` answer and `plan --diff` are one renderer.
-- The same three lines are demanded of both screens: if the walk ever
-- grew a diff of its own, one of these expects would go unanswered.
return scenario {
	name = "interactive-diff",
	cites = { "C07-03" },
	base = "lived-in",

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
