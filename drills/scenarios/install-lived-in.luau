--!strict
-- Day one on a Mac somebody already uses, with nothing stubbed.
--
-- The installer runs on the guest with the guest's own tools in front
-- of it: the real curl fetches the archive this run serves over HTTP,
-- the real shasum checks it, and the real tar unpacks it. What lands
-- in ~/.local/bin is the binary under test, arriving the way a
-- person's would. Every call any of them made is in the ledger, and
-- the contracts answer for it after the run.
--
-- The config is in place before the installer starts, so the walk at
-- the end is the attended apply a person sees on their first day:
-- one question, one change, and the machine it names. The clone half
-- of that flow is the stub drill's, where git is answered from a
-- contract; a real remote is not a drill's to reach.
return scenario {
	name = "install-lived-in",
	cites = { "C10-12", "C13-03" },
	base = "lived-in",
	only = "real",

	steps = {
		-- 1 · the machine starts with no release on it. The runner
		-- stands its own binary where a real install puts one, so
		-- that a verb can be run at all; this scenario is about the
		-- installer putting it there.
		sh [[rm -rf "$HOME/.local/bin"]],

		-- 2
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.hushlogin", { content = "\n" })
		]],

		-- 3 · the installer, on a terminal, so its walk goes on
		install {
			base = "drills:release",
			tty = { expect "apply 1 change? [y/N] ", send "y" },
		},

		-- 4
		expect.file("~/.local/bin/niwa"):exists(),

		-- 5 · the marker is the guard, and it is in the profile once
		expect.file("~/.zshrc"):contains("# added by niwa"),

		-- 6 · the walk applied the config the machine already held
		expect.file("~/.hushlogin"):exists(),

		-- 7 · one archive
		expect.calls("curl -fsSL --max-time 300"):count(1),

		-- 8 · and the checksum beside it
		expect.calls("curl -fsSL --max-time 60"):count(1),

		-- 9 · nothing on the machine changes before the checksum
		expect.calls("curl -fsSL --max-time 300"):before("shasum -a 256"),

		-- 10
		expect.calls("tar -xzf"):count(1),
	},
}
