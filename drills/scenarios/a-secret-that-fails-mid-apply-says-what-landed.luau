--!strict
-- The sealed file is there, so the plan finds the secret and draws a
-- whole plan. It will not open, so the run stops in the middle of
-- carrying that plan out. What was already done stays done, and the
-- error's last line says so instead of promising nothing changed.
return scenario {
	name = "a-secret-that-fails-mid-apply-says-what-landed",
	cites = { "C09-10", "C12-10" },
	base = "lived-in",
	only = "stub",

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.before-the-secret", { content = "before\n" })
			local token = niwa.secret("token")
			niwa.file("~/.netrc", {
				content = niwa.render("password {token}", { token = token }),
			})
			niwa.file("~/.after-the-secret", { content = "after\n" })
		]],

		-- 2 · a sealed file this machine's key cannot open. The plan
		--     asks whether the secret is somewhere, not what it is.
		sh [[mkdir -p $HOME/.config/niwa/secrets &&
			printf 'age-encryption.org/v1\ngarbage\n' \
				>$HOME/.config/niwa/secrets/token.age]],

		-- 3
		run "niwa apply --yes" { exit = 1, snapshot = "the-secret-that-would-not-open" },

		-- 4 · what stood before the secret landed
		expect.file("~/.before-the-secret"):exists(),

		-- 5, 6 · the rendered file and everything after it did not
		expect.file("~/.netrc"):absent(),
		expect.file("~/.after-the-secret"):absent(),
	},
}
