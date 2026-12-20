--!strict
-- Secrets resolve keychain first, then the sealed file in the repo.
-- `from = "keychain"` forces the first place; with no `from` at all
-- and the same name in both, the keychain still answers.
--
-- niwa asks the keychain through `security` and reads nothing but its
-- exit code and its one line of output, which is what keeps a
-- resolution place on a leash.
return scenario {
	name = "the-keychain-outranks-the-sealed-file",
	cites = { "C09-09" },
	base = "lived-in",
	only = "stub",

	retires = { "07.15", "07.16", "07.17", "07.17b" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			local token = niwa.secret { name = "kc-token", from = "keychain" }
			niwa.file("~/.kc", { content = niwa.render("token={token}", { token = token }) })
		]],

		-- 2
		run "niwa apply --yes",

		-- 3 · the keychain's own value landed
		expect.file("~/.kc"):contains("token=from-the-keychain"),

		-- 4 · read out of the keychain once, at apply time, through
		--     security and nothing else
		expect.calls("security find-generic-password -s niwa -a kc-token -w"):count(1),

		-- 5 · the same name, sealed into the repo as well
		run "niwa add secret kc-token" { stdin = [[from-the-age-file]] },

		-- 6 · and asked for with no place named
		given.config [[
			local niwa = require("@niwa")
			local token = niwa.secret("kc-token")
			niwa.file("~/.kc2", { content = niwa.render("token={token}", { token = token }) })
		]],

		-- 7, 8 · the keychain still answers first
		run "niwa apply --yes",
		expect.file("~/.kc2"):contains("token=from-the-keychain"),
	},
}
