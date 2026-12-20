--!strict
-- Every key the dashboard prints, one run each. The screen is a view:
-- a key runs the verb, and the verb's exit code is the dashboard's.
-- The dashboard reads a line (Out::prompt), so Esc is a byte on that
-- line and the key match's last arm backs out of anything else.
return scenario {
	name = "dashboard-keys",
	cites = { "C12-13" },
	base = "lived-in",
	only = "stub",

	steps = {
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.dash", { content = "one\n" })
			niwa.manual { "Sign in to Tailscale" }
		]],
		run "niwa" {
			tty = {
				expect "[a]pply  [p]lan  [r]eview  [t]ick  [u]pdate  [h]istory  [q]uit ",
				send "q",
			},
			snapshot = "q-never-confirms",
		},
		expect.file("~/.dash"):absent(),

		run "niwa" {
			tty = {
				expect "[a]pply  [p]lan  [r]eview  [t]ick  [u]pdate  [h]istory  [q]uit ",
				send "\27",
			},
		},
		expect.file("~/.dash"):absent(),

		run "niwa" {
			tty = {
				expect "[a]pply  [p]lan  [r]eview  [t]ick  [u]pdate  [h]istory  [q]uit ",
				send "z",
			},
			snapshot = "unrecognized-backs-out",
		},
		expect.file("~/.dash"):absent(),

		run "niwa" {
			exit = 2,
			tty = {
				expect "[a]pply  [p]lan  [r]eview  [t]ick  [u]pdate  [h]istory  [q]uit ",
				send "p",
				expect "would change",
			},
			snapshot = "p-is-the-plan-verb",
		},
		run "niwa" {
			tty = {
				expect "[a]pply  [p]lan  [r]eview  [t]ick  [u]pdate  [h]istory  [q]uit ",
				send "r",
				expect "nothing to pull · machine and config agree",
			},
		},
		run "niwa" {
			tty = {
				expect "[a]pply  [p]lan  [r]eview  [t]ick  [u]pdate  [h]istory  [q]uit ",
				send "u",
				expect "nothing to update · the lock already agrees",
			},
		},
		run "niwa" {
			tty = {
				expect "[a]pply  [p]lan  [r]eview  [t]ick  [u]pdate  [h]istory  [q]uit ",
				send "h",
				expect "no applies have changed anything yet",
			},
		},
		run "niwa" {
			tty = {
				expect "[a]pply  [p]lan  [r]eview  [t]ick  [u]pdate  [h]istory  [q]uit ",
				send "t",
				expect "1 · Sign in to Tailscale",
				expect "which one is done? (a number, or enter to cancel) ",
				send "1",
			},
			snapshot = "t-ticks-a-step",
		},
		run "niwa" {
			tty = {
				expect "[a]pply  [p]lan  [r]eview  [u]pdate  [h]istory  [q]uit ",
				send "t",
			},
			snapshot = "an-unprinted-key-backs-out",
		},
		run "niwa" {
			tty = {
				expect "[a]pply  [p]lan  [r]eview  [u]pdate  [h]istory  [q]uit ",
				send "q",
			},
			snapshot = "a-ticked-step-leaves-the-keys",
		},
		run "niwa" {
			tty = {
				expect "[a]pply  [p]lan  [r]eview  [u]pdate  [h]istory  [q]uit ",
				send "a",
				expect "apply 1 change? [y/N] ",
				send "y",
			},
			snapshot = "a-is-the-apply-verb",
		},
		expect.file("~/.dash"):exists(),
	},
}
