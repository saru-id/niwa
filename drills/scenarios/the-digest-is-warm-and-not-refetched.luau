--!strict
-- The watcher's weekly pass writes a digest, and the dashboard reads
-- that digest instead of going out to the network while a person
-- waits. Outdated counts wait there: niwa names what is behind and
-- wraps no upgrade verb.
--
-- A digest that is still fresh is not refetched. That is the whole
-- point of caching it, and the ledger is where it shows.
return scenario {
	name = "the-digest-is-warm-and-not-refetched",
	cites = { "C08-21", "C09-17", "C10-05", "C13-06" },
	base = "lived-in",
	only = "stub",

	retires = { "15.5", "15.6", "15.8", "15.9" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.brew.formula { "jq" }
		]],

		-- 2 · the formula is on the machine, and one release is pinned
		--     a version behind what the repository serves
		sh [[mkdir -p "$HOMEBREW_PREFIX/Cellar/jq/1.7.1" &&
			printf '{"installed_on_request":true}' \
				>"$HOMEBREW_PREFIX/Cellar/jq/1.7.1/INSTALL_RECEIPT.json" &&
			cat >"$HOME/.config/niwa/niwa.lock" <<'LOCK'
[github_release."live/repo"]
version = "1.0.0"
sha256 = "0000000000000000000000000000000000000000000000000000000000000000"
LOCK]],

		-- 3 · the weekly pass
		run "niwa check --notify",

		-- 4, 5, 6 · which leaves the counts behind
		expect.file("~/.local/state/niwa/digest.json"):exists(),
		expect.file("~/.local/state/niwa/digest.json"):contains("\"brew_outdated\": 2"),
		expect.file("~/.local/state/niwa/digest.json"):contains("\"lock_outdated\": 1"),

		-- 7 · and the dashboard renders them warm
		run "niwa" {
			tty = {
				expect "3 outdated · brew 2 · lock 1",
				expect "[q]uit ",
				send "q",
			},
		},

		-- 8 · a second pass over a fresh digest
		run "niwa check --notify",

		-- 9 · asked brew nothing it had already asked
		expect.calls("brew outdated --quiet"):unchanged_since(step(3)),
	},
}
