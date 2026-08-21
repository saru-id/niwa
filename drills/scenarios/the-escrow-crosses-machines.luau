--!strict
-- The sealing key is this machine's, and a repo cloned onto a second
-- machine cannot open a thing without it. `seal-key backup` escrows
-- the key under a passphrase, in the repo, as ciphertext; the second
-- machine is the same repo with no state of its own, and one
-- passphrase is what it takes to read the sealed secret there.
return scenario {
	name = "the-escrow-crosses-machines",
	cites = { "C09-13" },
	base = "lived-in",
	only = "stub",

	retires = { "07.18", "07.19", "07.20", "07.21", "07.22", "07.23" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			local token = niwa.secret("github-token")
			niwa.file("~/.netrc", {
				content = niwa.render("password {token}", { token = token }),
			})
		]],

		-- 2, 3
		run "niwa add secret github-token" { stdin = [[hunter2]] },
		run "niwa apply --yes",

		-- 4, 5 · the escrow is ciphertext in the repo
		run "niwa seal-key backup" { stdin = [[drill-passphrase]] },
		expect.file("~/.config/niwa/secrets/seal-key.age"):contains("age-encryption"),

		-- 6 · machine two: the same repo, and no state at all
		sh [[rm -rf "$HOME/.local/state/niwa" "$HOME/.netrc"]],

		-- 7 · a passphrase that is not the one does not open it
		run "niwa seal-key restore" { stdin = [[wrong-passphrase]], exit = 1 },

		-- 8 · the one that is, does
		run "niwa seal-key restore" { stdin = [[drill-passphrase]] },

		-- 9, 10 · so machine two reads the sealed secret
		run "niwa apply --yes",
		expect.file("~/.netrc"):contains("password hunter2"),
	},
}
