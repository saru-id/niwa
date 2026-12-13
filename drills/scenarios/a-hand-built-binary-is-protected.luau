--!strict
-- A binary a person built is the person's work. Where a release
-- binary stood, bytes niwa never wrote are protected: a plain apply
-- leaves them and says so. `--force` replaces them with the pinned
-- release, after archiving them, and undo brings them back.
--
-- No hand step stands between the forced apply and the undo, so L2
-- reads the pair: the person's binary returns with its bytes and its
-- mode. The binary is read by its bytes and its mode there, which is
-- what running it reads.
return scenario {
	name = "a-hand-built-binary-is-protected",
	cites = { "C05-11" },
	base = "lived-in",
	only = "stub",

	retires = { "09.22", "09.23", "09.24" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.github_release { repo = "drills/fd", bin = "fd" }
		]],

		-- 2, 3
		run "niwa update",
		run "niwa apply --yes",

		-- 4 · a person builds their own in its place
		sh [[printf '#!/bin/sh\necho hand-built\n' >"$HOME/.local/bin/fd" || exit 1
			chmod 755 "$HOME/.local/bin/fd"]],

		-- 5, 6 · 09.22 · a plain apply leaves it
		run "niwa apply --yes",
		sh [["$HOME/.local/bin/fd" | grep -q hand-built]],

		-- 7, 8, 9, 10 · 09.23 · force replaces it with the pinned
		--               release, and the person's bytes are archived
		--               first
		run "niwa apply --yes --force",
		expect.file("~/.local/bin/fd"):contains("the release binary of the drill world"),
		expect.file("~/.local/bin/fd"):mode("755"),
		expect.tree("~/.local/state/niwa/archive"):holds("hand-built"),

		-- 11, 12 · 09.24 · undo brings the person's binary back
		run "niwa undo --yes",
		sh [["$HOME/.local/bin/fd" | grep -q hand-built]],
	},
}
