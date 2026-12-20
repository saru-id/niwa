--!strict
-- Day one on a Mac out of the box.
--
-- The machine is the factory-new image: no package manager, nothing
-- in the home but what the operating system put there. The installer
-- fetches the release this run serves, checks it, lays the binary,
-- wires the profile, and walks on into the attended apply.
--
-- One half of C13-04 is not here. The pinned image ships the Command
-- Line Tools, so `xcode-select -p` answers and the installer's
-- trigger-and-wait never runs. Proving that branch needs an image
-- without them, which no base state has, so the stub scenario
-- the-installer-fetches-the-documented-release holds it.
return scenario {
	name = "install-fresh",
	cites = { "C01-04", "C10-12", "C13-03" },
	base = "factory-new",
	only = "real",

	steps = {
		-- 1 · the machine starts with no release on it. The runner
		-- stands its own binary where a real install puts one, so
		-- that a verb can be run at all; this scenario is about the
		-- installer putting it there.
		sh [[rm -rf "$HOME/.local/bin"]],

		-- 2 · and with no package manager, which is what "a machine
		-- with nothing on it" means on a Mac
		sh [[test ! -x /opt/homebrew/bin/brew]],

		-- 3
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.hushlogin", { content = "\n" })
		]],

		-- 4 · the installer, on a terminal, so its walk goes on
		install {
			base = "drills:release",
			tty = { expect "apply 1 change? [y/N] ", send "y" },
		},

		-- 5
		expect.file("~/.local/bin/niwa"):exists(),

		-- 6
		expect.file("~/.zshrc"):contains("# added by niwa"),

		-- 7 · the walk applied the config the machine already held
		expect.file("~/.hushlogin"):exists(),

		-- 8 · one archive
		expect.calls("curl -fsSL --max-time 300"):count(1),

		-- 9 · and the checksum beside it
		expect.calls("curl -fsSL --max-time 60"):count(1),

		-- 10 · nothing on the machine changes before the checksum
		expect.calls("curl -fsSL --max-time 300"):before("shasum -a 256"),

		-- 11
		expect.calls("tar -xzf"):count(1),
	},
}
