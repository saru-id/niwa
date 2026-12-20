--!strict
-- The one question and the walk, through a pseudo-terminal.
-- Attended apply asks once for the whole plan; --interactive asks per
-- item, and an item passed over stays pending.
return scenario {
	name = "interactive-apply-walk",
	cites = { "C07-02" },
	base = "lived-in",
	only = "stub",

	retires = { "02.24" },

	steps = {
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.zshrc", { content = "export EDITOR=nvim\n" })
		]],
		run "niwa apply" {
			tty = { expect "apply 1 change? [y/N] ", send "y" },
			snapshot = "attended-asks-once",
		},
		expect.file("~/.zshrc"):contains("export EDITOR=nvim"),

		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.zshrc", { content = "export EDITOR=nvim\n" })
			niwa.file("~/.gitconfig", { content = "[user]\n\tname = niwa\n" })
			niwa.file("~/.hushlogin", { content = "\n" })
		]],
		run "niwa apply --interactive" {
			tty = {
				expect "file:~/.gitconfig · [y]es [s]kip [d]iff [a]ll [q]uit ",
				send "y",
				expect "file:~/.hushlogin · [y]es [s]kip [d]iff [a]ll [q]uit ",
				send "s",
			},
			snapshot = "the-walk",
		},
		expect.file("~/.gitconfig"):exists(),
		expect.file("~/.hushlogin"):absent(),
	},
}
