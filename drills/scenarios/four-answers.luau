--!strict
-- The four answers, on both walks.
-- Apply's walk: q cancels the run, s passes one item over and that
-- item is still pending on the next plan, a stops asking.
-- Pull's walk: a accepts, e accepts too, because the editor opens
-- only for settings flips and unmanaged packages. n is remembered,
-- and s returns next time.
return scenario {
	name = "four-answers",
	cites = { "C08-02" },
	base = "lived-in",
	only = "stub",

	steps = {
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.walk-a", { content = "a\n" })
			niwa.file("~/.walk-b", { content = "b\n" })
			niwa.file("~/.walk-c", { content = "c\n" })
		]],
		run "niwa apply --interactive" {
			exit = 1,
			tty = {
				expect "file:~/.walk-a · [y]es [s]kip [d]iff [a]ll [q]uit ",
				send "q",
			},
			snapshot = "quit-changes-nothing",
		},
		expect.file("~/.walk-a"):absent(),
		expect.file("~/.walk-b"):absent(),
		expect.file("~/.walk-c"):absent(),

		run "niwa apply --interactive" {
			tty = {
				expect "file:~/.walk-a · [y]es [s]kip [d]iff [a]ll [q]uit ",
				send "s",
				expect "file:~/.walk-b · [y]es [s]kip [d]iff [a]ll [q]uit ",
				send "a",
			},
			snapshot = "skip-one-take-the-rest",
		},
		expect.file("~/.walk-a"):absent(),
		expect.file("~/.walk-b"):exists(),
		expect.file("~/.walk-c"):exists(),
		run "niwa plan" { exit = 2, snapshot = "the-skipped-item-is-still-pending" },

		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.walk-a", { content = "a\n" })
			niwa.file("~/.walk-b", { content = "b\n" })
			niwa.file("~/.walk-c", { content = "c\n" })
			niwa.file("~/.pull-a", { content = "a\n" })
			niwa.file("~/.pull-e", { content = "e\n" })
			niwa.file("~/.pull-n", { content = "n\n" })
			niwa.file("~/.pull-s", { content = "s\n" })
		]],
		run "niwa apply --yes",
		expect.file("~/.walk-a"):exists(),
		expect.file("~/.pull-a"):exists(),
		expect.file("~/.pull-e"):exists(),

		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.walk-a", { content = "a\n" })
			niwa.file("~/.walk-b", { content = "b\n" })
			niwa.file("~/.walk-c", { content = "c\n" })
		]],
		run "niwa pull" {
			tty = {
				expect "file:~/.pull-a is no longer declared · accepting removes it",
				expect "[a]pply  [e]dit  [n]ever  [s]kip ",
				send "a",
				expect "file:~/.pull-e is no longer declared · accepting removes it",
				expect "[a]pply  [e]dit  [n]ever  [s]kip ",
				send "e",
				expect "file:~/.pull-n is no longer declared · accepting removes it",
				expect "[a]pply  [e]dit  [n]ever  [s]kip ",
				send "n",
				expect "file:~/.pull-s is no longer declared · accepting removes it",
				expect "[a]pply  [e]dit  [n]ever  [s]kip ",
				send "s",
			},
			snapshot = "the-pull-walk",
		},
		expect.file("~/.pull-a"):absent(),
		expect.file("~/.pull-e"):absent(),
		expect.file("~/.pull-n"):exists(),
		expect.file("~/.pull-s"):exists(),

		run "niwa pull" {
			tty = {
				expect "file:~/.pull-s is no longer declared · accepting removes it",
				expect "[a]pply  [e]dit  [n]ever  [s]kip ",
				send "s",
			},
			snapshot = "skip-returns-never-does-not",
		},
	},
}
