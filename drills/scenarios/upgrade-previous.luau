--!strict
-- The previous release, then this one over it.
--
-- The old binary comes off the retention path the site publishes, so
-- the fetch is the retention claim: `https://niwa.rs/release/<file>`
-- answers for a version that is no longer the current one. It applies
-- a config and writes the journal. Then the build under test is
-- installed over it, reads that journal, and goes on governing the
-- same machine.
--
-- It is one hop of a young format, and the file says so rather than
-- claiming more: both releases write journal schema 1, so nothing
-- here migrates anything yet. What it proves is that the upgrade path
-- is walkable end to end, on a real machine, with the real artifacts.
--
-- The lockfile half of C13-14 is not read here. `niwa update` is what
-- writes `niwa.lock`, and updating needs a version-resolved
-- declaration, which means a network this scenario has no business
-- reaching. The unit tests hold that half.
return scenario {
	name = "upgrade-previous",
	cites = { "C13-14" },
	base = "lived-in",
	only = "real",

	steps = {
		-- 1 · the machine starts with no release on it, so the two
		-- installs below are the only niwa it ever has.
		sh [[rm -rf "$HOME/.local/bin"]],

		-- 2 · the previous release, from where the site keeps it.
		-- No config is on the machine yet, so the installer prints
		-- the next steps rather than walking into an apply.
		install {
			version = "0.1.1",
			base = "https://niwa.rs/release",
		},

		-- 3
		run "niwa --version" { contains = { "0.1.1" } },

		-- 4
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.governed", { content = "by both releases\n" })
		]],

		-- 5 · the old release governs the machine and writes the
		-- journal this scenario is about
		run "niwa apply --yes",

		-- 6
		expect.file("~/.governed"):exists(),

		-- 7 · the build under test, over the release that was there.
		-- Its walk meets a machine that already matches the config,
		-- so it applies nothing and asks nothing.
		install { base = "drills:release" },

		-- 8
		run "niwa --version" { lacks = { "0.1.1" } },

		-- 9 · the new binary reads what the old one wrote, rather
		-- than refusing it
		run "niwa plan",

		-- 10 · and goes on governing the same machine
		run "niwa apply --yes",

		-- 11
		expect.file("~/.governed"):exists(),

		-- 12 · the apply the old release recorded is still there,
		-- and the new binary reads it out of the journal the old one
		-- wrote. The identity is spelled without the home, because a
		-- needle carrying one would be expanded and the journal keeps
		-- the tilde.
		run "niwa history" { contains = { "#1", ".governed" } },
	},
}
