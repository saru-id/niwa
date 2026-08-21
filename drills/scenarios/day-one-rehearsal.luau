--!strict
-- The line the site prints, run as it is printed.
--
-- Nothing here is this checkout's: the installer is told no version
-- and no base, so it fetches what `https://niwa.rs/release` publishes
-- over real DNS and real TLS, and the binary that ends up in
-- ~/.local/bin is the artifact a person downloads. The machine is a
-- Mac out of the box.
--
-- The one thing this scenario does not rehearse is the config coming
-- from a remote. `--config` clones with git, and a drill reaches no
-- remote of anybody's, so the config is already on the machine and
-- the installer walks straight into the apply.
return scenario {
	name = "day-one-rehearsal",
	cites = { "C13-13" },
	base = "factory-new",
	only = "real",

	steps = {
		-- 1 · the machine starts with no release on it. The runner
		-- stands its own binary where a real install puts one, so
		-- that a verb can be run at all; here the published release
		-- is what stands there instead.
		sh [[rm -rf "$HOME/.local/bin"]],

		-- 2
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.hushlogin", { content = "\n" })
		]],

		-- 3 · the installer, told nothing, on a terminal
		install {
			tty = { expect "apply 1 change? [y/N] ", send "y" },
		},

		-- 4
		expect.file("~/.local/bin/niwa"):exists(),

		-- 5
		expect.file("~/.zshrc"):contains("# added by niwa"),

		-- 6 · the published binary applied the config
		expect.file("~/.hushlogin"):exists(),

		-- 7 · and wrote the journal it governs from
		expect.file("~/.local/state/niwa/journal.json"):exists(),

		-- 8 · one archive, and the checksum beside it
		expect.calls("curl -fsSL --max-time 300"):count(1),

		-- 9 · nothing on the machine changes before the checksum
		expect.calls("curl -fsSL --max-time 300"):before("shasum -a 256"),
	},
}
