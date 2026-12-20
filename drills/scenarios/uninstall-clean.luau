--!strict
-- What uninstall takes and what it leaves, over a real home.
--
-- The install this uninstall is about is a real one: the installer
-- fetched the release and laid the binary. So "removes exactly what
-- was installed" is read here against a machine that was really
-- installed onto, and L6 walks a home macOS has been writing to the
-- whole time.
--
-- The PATH line stays. C11-04 names the binary, the watcher and the
-- completions, and a line in a person's own profile is none of the
-- three.
return scenario {
	name = "uninstall-clean",
	cites = { "C11-04", "C13-02" },
	base = "lived-in",
	only = "real",

	steps = {
		-- 1 · the machine starts with no release on it. The runner
		-- stands its own binary where a real install puts one, so
		-- that a verb can be run at all; the installer is what puts
		-- it there for this scenario.
		sh [[rm -rf "$HOME/.local/bin"]],

		-- 2 · the installer with no config on the machine, so it
		-- prints the next steps rather than walking into an apply
		install { base = "drills:release" },

		-- 3
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.kept-after-uninstall", { content = "the machine's own" })
		]],

		-- 4
		run "niwa apply --yes",

		-- 5
		expect.file("~/.kept-after-uninstall"):exists(),

		-- 6 · a file that is nobody's declaration, to be left alone
		sh [[printf 'mine\n' >"$HOME/.a-file-of-my-own"]],

		-- 7
		run "niwa uninstall",

		-- 8 · the binary the installer laid is gone
		expect.file("~/.local/bin/niwa"):absent(),

		-- 9 · what the config laid down is the machine's, not niwa's
		expect.file("~/.kept-after-uninstall"):exists(),

		-- 10 · and so is what nothing declared
		expect.file("~/.a-file-of-my-own"):exists(),

		-- 11 · the undo history outlives the tool that wrote it
		expect.file("~/.local/state/niwa/journal.json"):exists(),

		-- 12 · the config repo is the person's
		expect.file("~/.config/niwa/init.luau"):exists(),
	},
}
