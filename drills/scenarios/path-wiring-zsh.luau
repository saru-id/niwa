--!strict
-- The PATH line the installer writes, read back by a real shell.
--
-- The marker comment is the guard. The installer writes the line when
-- it is absent and leaves it alone when it is there, and running the
-- installer twice is what proves the second half. What the stub world
-- cannot prove is the line working: here zsh reads the profile the
-- installer edited, and the bare name resolves to the file the
-- installer laid.
return scenario {
	name = "path-wiring-zsh",
	cites = { "C13-03" },
	base = "lived-in",
	only = "real",

	steps = {
		-- 1 · the machine starts with no release on it. The runner
		-- stands its own binary where a real install puts one, so
		-- that a verb can be run at all; this scenario is about the
		-- installer putting it there.
		sh [[rm -rf "$HOME/.local/bin"]],

		-- 2 · the installer with no config on the machine, which is
		-- the day one that prints the next steps instead of walking
		install { base = "drills:release" },

		-- 3
		expect.file("~/.local/bin/niwa"):exists(),

		-- 4
		expect.file("~/.zshrc"):contains("# added by niwa"),

		-- 5 · a shell that reads that profile finds the binary by
		-- name. The profile is read by an interactive shell, which is
		-- the shell a person types the name into.
		sh [[test "$(zsh -ic 'command -v niwa' 2>/dev/null)" = "$HOME/.local/bin/niwa"]],

		-- 6 · the same installer again, on the machine it left
		install { base = "drills:release" },

		-- 7 · it fetched and unpacked again
		expect.calls("tar -xzf"):count(2),

		-- 8 · and wired nothing a second time. The count is asked by
		-- hand because no assertion counts lines, and the marker
		-- standing twice is the failure this is here for.
		sh [[test "$(grep -c 'added by niwa' "$HOME/.zshrc")" -eq 1]],

		-- 9 · the machine this scenario ends on is a configured one,
		-- governed by the binary the installer laid
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.hushlogin", { content = "\n" })
		]],

		-- 10
		run "niwa apply --yes",
	},
}
