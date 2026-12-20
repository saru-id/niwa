--!strict
-- The machine will not let this run ask the keychain. The plan fails
-- naming every place it looked, and it looks the same to niwa as a
-- keychain that simply does not hold the secret: `keychain_has` reads
-- the exit code and nothing else. What this proves is the listing.
return scenario {
	name = "keychain-denied",
	cites = { "C09-09", "C09-10" },
	base = "lived-in",
	only = "stub",

	retires = { "07.1", "07.2", "07.3", "07.4" },

	wounds = stub {
		security = on_find_generic_password { behavior.deny(), during = step(2) },
	},

	steps = {
		-- 1 · the secret is one the machine's keychain holds
		given.config [[
			local niwa = require("@niwa")
			local token = niwa.secret("deploy-token")
			niwa.file("~/.netrc", {
				content = niwa.render("machine example login me password {token}",
				                      { token = token }),
				mode = "600",
			})
		]],

		-- 2 · denied: the plan fails, naming both places it looked
		run "niwa plan" { exit = 1, snapshot = "both-places-it-looked" },

		-- 3 · and the run stopped before any work
		expect.file("~/.netrc"):absent(),

		-- 4 · the behavior's step has passed; the keychain answers
		run "niwa plan" { exit = 2, snapshot = "the-keychain-holds-it" },
	},
}
