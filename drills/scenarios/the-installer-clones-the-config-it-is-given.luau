--!strict
-- The installer clones the config it is given, and with no terminal
-- it prints the steps that come next instead of walking them.
--
-- `--config` names a repository by its path, `~/seed`, which a hand
-- step lays. The installer clones it into ~/.config/niwa. It runs on
-- pipes in a session with no controlling terminal, the way `curl | sh`
-- runs in CI, so /dev/tty does not open and the walk stays printed:
-- the sealing key, the plan, the apply. The binary the release laid
-- prints every call made of it and whether its stdin was a terminal,
-- and the screen shows no such line: nothing interactive ran.
return scenario {
	name = "the-installer-clones-the-config-it-is-given",
	cites = { "C10-12" },
	base = "lived-in",
	only = "stub",

	steps = {
		-- 1 · the config repository, at a path in the home
		sh [[git init -q -b main "$HOME/seed" || exit 1
			printf 'local niwa = require("@niwa")\nniwa.file("~/.cloned", { content = "from the fleet" })\n' \
				>"$HOME/seed/init.luau" || exit 1
			git -C "$HOME/seed" add -A || exit 1
			git -C "$HOME/seed" commit -qm seed]],

		-- 2 · the installer, told to clone it, and with no terminal
		install {
			version = "0.1.2",
			base = "https://drills.invalid/release",
			args = { "--config", "~/seed" },
			tty = false,
			contains = {
				"your config is at",
				"next, in a new shell:",
				"niwa seal-key restore",
				"niwa plan",
			},
			lacks = { "stdin is" },
		},

		-- 3 · the clone is the repository's
		expect.file("~/.config/niwa/init.luau"):contains("from the fleet"),
	},
}
