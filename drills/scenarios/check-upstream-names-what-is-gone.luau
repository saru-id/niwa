--!strict
-- What you declared can vanish upstream without anything on this
-- machine failing. `check --upstream` goes and asks: a formula
-- Homebrew no longer serves and a repository that answers 404 are
-- both named, by identity, and the check fails. Take them out and the
-- same command says everything is still there.
return scenario {
	name = "check-upstream-names-what-is-gone",
	cites = { "C09-17" },
	base = "lived-in",
	only = "stub",

	retires = { "15.1", "15.2", "15.3", "15.4" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.brew.formula { "jq", "ghost-formula" }
		]],

		-- 2 · one formula this machine already has, and two pinned
		--     repositories, one of which is gone
		sh [[mkdir -p "$HOMEBREW_PREFIX/Cellar/jq/1.7.1" &&
			printf '{"installed_on_request":true}' \
				>"$HOMEBREW_PREFIX/Cellar/jq/1.7.1/INSTALL_RECEIPT.json" &&
			cat >"$HOME/.config/niwa/niwa.lock" <<'LOCK'
[github_release."live/repo"]
version = "1.0.0"
sha256 = "0000000000000000000000000000000000000000000000000000000000000000"

[github_release."dead/repo"]
version = "2.0.0"
sha256 = "0000000000000000000000000000000000000000000000000000000000000000"
LOCK]],

		-- 3 · the survey, spoken
		run "niwa check --upstream" { exit = 1, snapshot = "what-is-gone-upstream" },

		-- 4, 5 · take the two ghosts out
		given.config [[
			local niwa = require("@niwa")
			niwa.brew.formula { "jq" }
		]],
		sh [[cat >"$HOME/.config/niwa/niwa.lock" <<'LOCK'
[github_release."live/repo"]
version = "1.0.0"
sha256 = "0000000000000000000000000000000000000000000000000000000000000000"
LOCK]],

		-- 6 · and the same command answers the other way
		run "niwa check --upstream" { contains = { "still exists upstream" } },
	},
}
