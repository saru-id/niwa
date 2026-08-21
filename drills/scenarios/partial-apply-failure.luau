--!strict
-- One brew invocation, two formulae, two outcomes. The machine has no
-- bottle for one of them, so the batch is partly done: the counts say
-- what landed and what was not reached, and the re-run asks only for
-- the one that is still missing.
--
-- Nothing here is a behavior. Which formulae this machine can build is
-- the contract's own fixture, because a per-item outcome is a fact
-- about the machine and not a wound in it.
return scenario {
	name = "partial-apply-failure",
	cites = { "C07-15", "C07-16", "C07-17", "C07-18" },
	base = "lived-in",

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.before-one", { content = "one" })
			niwa.file("~/.before-two", { content = "two" })
			niwa.brew.formula { "hello", "broken" }
			-- The barrier: a batch that half failed still halts the run.
			niwa.file("~/.after-the-batch", { content = "made it" })
		]],

		-- 2 · one invocation, one receipt, one refusal
		run "niwa apply --yes" { exit = 1, snapshot = "the-partly-done-batch" },

		-- 3, 4 · what came before the batch landed
		expect.file("~/.before-one"):exists(),
		expect.file("~/.before-two"):exists(),

		-- 5 · what came after it did not
		expect.file("~/.after-the-batch"):absent(),

		-- 6 · the re-run asks for what is still missing and nothing
		--     else: hello's receipt is on the machine, so brew is
		--     asked only about broken
		run "niwa apply --yes" { exit = 1, snapshot = "the-re-run-asks-only-for-broken" },

		-- 7 · the ledger says the same thing the screen does: one
		--     invocation for the one package still missing, and the
		--     batch of step 2 is not it
		expect.calls("brew install broken"):count(1),

		-- 8 · the package the machine cannot build is marked a
		--     nice-to-have
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.before-one", { content = "one" })
			niwa.file("~/.before-two", { content = "two" })
			niwa.brew.formula "hello"
			niwa.brew.formula { name = "broken", optional = true }
			niwa.file("~/.after-the-batch", { content = "made it" })
		]],

		-- 9, 10 · so the same failure no longer halts the run, and the
		--         work it had left finishes
		run "niwa apply --yes" { snapshot = "the-optional-failure-does-not-halt" },
		expect.file("~/.after-the-batch"):exists(),
	},
}
