--!strict
-- Ambient rot never interrupts. The weekly pass over a machine whose
-- declarations all still exist upstream posts nothing at all; the
-- counts wait in the dashboard. A declaration that has actually gone
-- is the one thing worth a notification, and it says how many.
return scenario {
	name = "only-breakage-pings",
	cites = { "C08-18", "C13-06" },
	base = "lived-in",
	only = "stub",

	retires = { "15.7", "15.10" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.brew.formula { "jq" }
		]],

		-- 2
		sh [[mkdir -p "$HOMEBREW_PREFIX/Cellar/jq/1.7.1" &&
			printf '{"installed_on_request":true}' \
				>"$HOMEBREW_PREFIX/Cellar/jq/1.7.1/INSTALL_RECEIPT.json"]],

		-- 3, 4 · nothing is broken, so nothing interrupts
		run "niwa check --notify",
		expect.file("~/.notifications"):absent(),

		-- 5 · now one declaration has gone upstream
		given.config [[
			local niwa = require("@niwa")
			niwa.brew.formula { "jq", "ghost-formula" }
		]],

		-- 6 · and the digest is due again
		sh [[rm -f "$HOME/.local/state/niwa/digest.json"]],

		-- 7, 8 · which is the one rot ping there is, counted
		run "niwa check --notify",
		expect.file("~/.notifications"):contains("gone upstream: 1 declared thing"),
	},
}
