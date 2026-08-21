--!strict
-- One brew invocation, two formulae, two outcomes. The machine has no
-- bottle for one of them, so the batch is partly done: the counts say
-- what landed and what was not reached, and the re-run asks only for
-- the one that is still missing.
--
-- Fix the cause by hand and the next run carries on to the end it
-- never reached. Mark the same package a nice-to-have and the failure
-- stops halting anything, while the config that asked whether it made
-- it leaves its dependent declaration out.
--
-- Nothing here is a behavior. Which formulae this machine can build is
-- the contract's own fixture, because a per-item outcome is a fact
-- about the machine and not a wound in it.
return scenario {
	name = "partial-apply-failure",
	cites = { "C07-15", "C07-16", "C07-17", "C07-18" },
	base = "lived-in",
	only = "stub",

	retires = {
		"03.10",
		"03.11",
		"03.12",
		"03.12b",
		"03.12c",
		"03.12d",
		"03.13",
		"03.14",
		"03.15",
	},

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

		-- 8 · the cause is fixed by hand: this machine can build
		--     broken after all
		sh [[mkdir -p "$HOMEBREW_PREFIX/Cellar/broken/1.0.0" &&
			printf '{"installed_on_request":true}' \
				>"$HOMEBREW_PREFIX/Cellar/broken/1.0.0/INSTALL_RECEIPT.json"]],

		-- 9, 10 · so the run carries on to the end it never reached
		run "niwa apply --yes",
		expect.file("~/.after-the-batch"):exists(),

		-- 11 · back to a machine that cannot build it, and to a run
		--      that never got past it
		sh [[rm -rf "$HOMEBREW_PREFIX/Cellar/broken" "$HOME/.after-the-batch"]],

		-- 12 · the package the machine cannot build is marked a
		--      nice-to-have, and the config that depends on it asks
		--      whether it made it
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.before-one", { content = "one" })
			niwa.file("~/.before-two", { content = "two" })
			niwa.brew.formula "hello"
			local nice = niwa.brew.formula { name = "broken", optional = true }
			if not nice.failed then
				niwa.file("~/.nice-configured", { content = "configured" })
			end
			niwa.file("~/.after-the-batch", { content = "made it" })
		]],

		-- 13, 14 · so the same failure no longer halts the run, and
		--          the work it had left finishes
		run "niwa apply --yes" { snapshot = "the-optional-failure-does-not-halt" },
		expect.file("~/.after-the-batch"):exists(),

		-- 15 · the branch on the result skipped what depended on it
		expect.file("~/.nice-configured"):absent(),
	},
}
