--!strict
-- A package this run installed goes back out again on undo, and niwa
-- reads it gone from the receipt rather than from brew's exit code.
--
-- The middle of the scenario is the other half of the same reading: a
-- package that vanishes behind niwa's back is pending again, and the
-- apply after it puts the machine back. So the undo at the end
-- reverses an apply that installed the package a second time, and the
-- machine it leaves is the machine that apply found.
return scenario {
	name = "undo-uninstalls-what-the-run-installed",
	cites = { "C03-07", "C09-04" },
	base = "lived-in",
	only = "stub",

	retires = { "03.16", "03.17", "03.18" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.brew.formula "hyperfine"
		]],

		-- 2 · a machine with Homebrew on it has the rooms brew fills
		sh [[mkdir -p "$HOMEBREW_PREFIX/Cellar" "$HOMEBREW_PREFIX/Caskroom"]],

		-- 3, 4 · the package installed, read back through the receipt
		run "niwa apply --yes",
		run "niwa plan",

		-- 5 · and now it vanishes behind niwa's back
		sh [[rm -rf "$HOMEBREW_PREFIX/Cellar/hyperfine"]],

		-- 6, 7 · which niwa sees, and the apply puts back
		run "niwa plan" { exit = 2 },
		run "niwa apply --yes",

		-- 8
		run "niwa undo --yes",

		-- 9 · undo asked brew to take back what the run installed
		expect.calls("brew uninstall hyperfine"):count(1),

		-- 10 · and the receipt is gone, so the declaration is pending
		run "niwa plan" { exit = 2 },
	},
}
