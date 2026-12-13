--!strict
-- An undo that cannot finish keeps what it did not take back. Two
-- files land in one apply, the older one over a file a person made.
-- With that file's archive destroyed, undo reverses the newer file,
-- fails on the older one, and says so. The next undo still knows the
-- one change it has left.
return scenario {
	name = "undo-stops-at-a-destroyed-archive",
	cites = { "C07-19", "C09-03" },
	base = "lived-in",
	only = "stub",

	retires = { "02.16", "02.17", "02.18", "02.19" },

	steps = {
		-- 1
		sh [[echo "hand-made" >"$HOME/.undo-keeper"]],

		-- 2
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.undo-keeper", { content = "niwa's version" })
			niwa.file("~/.undo-newer", { content = "second step" })
		]],

		-- 3
		run "niwa apply --yes --force",

		-- 4 · the bytes the older file displaced are gone
		sh [[rm -rf "$HOME/.local/state/niwa/archive/file:~_s.undo-keeper"]],

		-- 5, 6 · undo reverses the newer file and stops at the older
		run "niwa undo --yes" { exit = 1, snapshot = "the-archive-is-gone" },
		expect.file("~/.undo-newer"):absent(),

		-- 7 · the change it could not reverse is still the journal's
		run "niwa undo --yes" { exit = 1, snapshot = "one-change-is-left" },
	},
}
