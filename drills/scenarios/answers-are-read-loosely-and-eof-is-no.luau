--!strict
-- An answer is read in any case, and a closed input is never a yes.
-- An uppercase Y takes an item in the walk, and an uppercase YES takes
-- the undo. An end of file on the walk's question cancels the run, and
-- so does a plain n to the one question an attended apply asks. Neither
-- changes anything.
return scenario {
	name = "answers-are-read-loosely-and-eof-is-no",
	cites = { "C07-01", "C07-02", "C08-02", "C09-03" },
	base = "lived-in",
	only = "stub",

	retires = { "02.20", "02.21", "02.22", "02.23" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.walk-case", { content = "walked" })
		]],

		-- 2, 3
		run "niwa apply --interactive" {
			tty = {
				expect "file:~/.walk-case · [y]es [s]kip [d]iff [a]ll [q]uit ",
				send "Y",
			},
		},
		expect.file("~/.walk-case"):contains("walked"),

		-- 4, 5
		run "niwa undo" {
			tty = { expect "undo 1 change? [y/N] ", send "YES" },
		},
		expect.file("~/.walk-case"):absent(),

		-- 6, 7 · Control-D at the start of a line is an end of file on
		--       a terminal. The walk asks again after an answer it does
		--       not know, so a cancel with no second question is the
		--       end of file read as no.
		run "niwa apply --interactive" {
			exit = 1,
			tty = {
				expect "file:~/.walk-case · [y]es [s]kip [d]iff [a]ll [q]uit ",
				send "\4",
			},
			snapshot = "end-of-file-cancels-the-walk",
		},
		expect.file("~/.walk-case"):absent(),

		-- 8, 9
		run "niwa apply" {
			exit = 1,
			tty = { expect "apply 1 change? [y/N] ", send "n" },
			snapshot = "no-to-the-one-question",
		},
		expect.file("~/.walk-case"):absent(),
	},
}
