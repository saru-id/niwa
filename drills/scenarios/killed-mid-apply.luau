--!strict
-- An apply killed between two resources. What landed is journalled
-- and stays landed, what had not started is not there, and the apply
-- after it finishes the job without redoing the work already done.
--
-- The kill is a rendezvous, not a stopwatch. `at.step(8)` names the
-- eighth call niwa makes to a tool the machine inventories, and the
-- ninth call stands frozen with none of its own work done until the
-- run is dead. So the machine below is the same machine every time.
-- Seven of those eight are niwa reading the terminal's width and
-- gathering the machine's facts once per pass; the eighth is the
-- first formula. A niwa that asked its machine something else on the
-- way in would move the kill, and the assertions below are what says
-- so out loud rather than passing on a run cut somewhere else.
return scenario {
	name = "killed-mid-apply",
	cites = { "C07-18", "C07-19" },
	base = "lived-in",
	only = "stub",

	steps = {
		-- 1 · the file between the two formulae splits the batch, so
		--     each formula is an invocation of its own and there is a
		--     resource between them for the kill to land after
		given.config [[
			local niwa = require("@niwa")
			niwa.brew.formula "hello"
			niwa.file("~/.between-two-formulae", { content = "between" })
			niwa.brew.formula "tree"
		]],

		-- 2 · a machine with Homebrew on it has the room brew fills
		sh [[mkdir -p "$HOMEBREW_PREFIX/Cellar"]],

		-- 3 · killed after the first formula and before the second
		run "niwa apply --yes" { kill = at.step(8) },

		-- 4, 5 · the two resources that landed are on the machine
		expect.file("~/.between-two-formulae"):exists(),
		expect.calls("brew install hello"):count(1),

		-- 6 · and the third never started: the frozen call laid
		--     nothing and wrote no ledger line of its own
		expect.calls("brew install tree"):count(0),

		-- 7, 8, 9 · the journal was written as the effects landed, so
		--           a run that was killed still left a record naming
		--           what it did and nothing it did not
		expect.file("~/.local/state/niwa/journal.json"):contains("brew.formula:hello"),
		-- the identity is spelled with the tilde the config used, and
		-- a needle holding one would be expanded before the search
		expect.file("~/.local/state/niwa/journal.json"):contains(".between-two-formulae"),
		expect.file("~/.local/state/niwa/journal.json"):lacks("brew.formula:tree"),

		-- 10 · the run after it continues from there
		run "niwa apply --yes" { snapshot = "the-re-run-finishes" },

		-- 11 · the formula that landed is not installed twice
		expect.calls("brew install hello"):count(1),

		-- 12 · and the one that never started lands now
		expect.calls("brew install tree"):count(1),
	},
}
