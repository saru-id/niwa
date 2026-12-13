--!strict
-- A hand edit to a file niwa wrote is a person's work. Apply leaves it
-- in place and says how to take it. --force takes it, archiving the
-- hand edit first, and undo puts the hand edit back with the mode it
-- wore. Undo then walks back to the oldest apply and stops there
-- without an error. L2 holds the undo of the forced apply to the
-- machine as it stood before that apply.
return scenario {
	name = "force-takes-a-hand-edit-and-undo-returns-it",
	cites = { "C07-13", "C09-01", "C09-03", "C09-04", "C11-05" },
	base = "lived-in",
	only = "stub",

	retires = { "02.7", "02.8", "02.9", "02.10", "02.11", "02.11b", "02.12" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.zshrc", { content = "export EDITOR=nvim\n" })
		]],

		-- 2
		run "niwa apply --yes",

		-- 3 · a person edits the file niwa wrote
		sh [[printf 'export EDITOR=vim # mine\n' >"$HOME/.zshrc" && chmod 640 "$HOME/.zshrc"]],

		-- 4, 5 · apply protects it and shows the difference
		run "niwa apply --yes" { snapshot = "a-hand-edit-is-protected" },
		expect.file("~/.zshrc"):contains("mine"),

		-- 6
		run "niwa apply --yes --force",

		-- 7, 8 · the file holds what is declared, so the plan is clean,
		--        and the hand edit sits in the archive
		run "niwa plan",
		expect.tree("~/.local/state/niwa/archive"):holds("mine"),

		-- 9
		run "niwa undo --yes",

		-- 10, 11 · the hand edit is back, with its mode
		expect.file("~/.zshrc"):contains("mine"),
		expect.file("~/.zshrc"):mode("640"),

		-- 12, 13 · undo reaches the oldest apply and stops quietly
		run "niwa undo --yes",
		run "niwa undo --yes" { snapshot = "undo-bottoms-out" },
	},
}
