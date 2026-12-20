--!strict
-- A config's own code runs on one clock and the effects the engine
-- drives run on another. This machine shortens the first to 800ms and
-- makes the install take 1500ms, so an installer that outlasts the
-- config clock lands anyway and the script still has lines to run
-- afterwards.
--
-- The file declared after the formula is the barrier. A batch flushes
-- at it, so the wait happens with the script part way down the page,
-- and the file arriving is the script having resumed.
return scenario {
	name = "a-slow-install-does-not-kill-the-run",
	-- No claims matrix row names the two clocks apart. What this
	-- scenario guards is the boundary in src/luau/mod.rs: an execute
	-- pass built from the config clock kills this run.
	cites = {},
	base = "lived-in",
	only = "stub",

	retires = { "16.1", "16.2", "16.3" },

	knobs = { NIWA_SCRIPT_CAP = "800ms" },

	wounds = stub {
		brew = on_install { behavior.slow("1500ms"), during = step(2) },
	},

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.brew.formula { "slowpoke" }
			niwa.file("~/.after-the-wait", { content = "made it" })
		]],

		-- 2 · the install takes longer than the config clock allows
		run "niwa apply --yes",

		-- 3 · and the script kept running after the wait
		expect.file("~/.after-the-wait"):exists(),

		-- 4 · the install landed: a converged plan is what the receipt
		--     brew left behind reads as
		run "niwa plan",
	},
}
