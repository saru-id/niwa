--!strict
-- An archive older than ninety days that no journaled apply refers to
-- goes on the next apply, directory and all, even when that apply has
-- nothing else to do. The age is the file's modification time, so the
-- hand step backdates it.
return scenario {
	name = "a-stale-archive-is-pruned",
	cites = { "C09-06" },
	base = "lived-in",
	only = "stub",

	retires = { "02.14", "02.15" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.zshrc", { content = "export EDITOR=nvim\n" })
		]],

		-- 2
		run "niwa apply --yes",

		-- 3 · an archive from 2020 that nothing refers to
		sh [[stale="$HOME/.local/state/niwa/archive/drill-stale" &&
			mkdir -p "$stale" &&
			echo "old bytes" >"$stale/0000000000000000000000000000000000000000000000000000000000000000" &&
			/usr/bin/touch -t 202001010000 "$stale/0000000000000000000000000000000000000000000000000000000000000000"]],

		-- 4, 5 · a converged apply still succeeds, and the archive is gone
		run "niwa apply --yes",
		expect.file("~/.local/state/niwa/archive/drill-stale"):absent(),
	},
}
