--!strict
-- `doctor` answers for the safety net. On a healthy machine it passes,
-- `--deep` included. A config that reads a secret nobody stored fails
-- it, and the failure names the secret. No apply runs in between, so
-- doctor reads the config and not the machine.
return scenario {
	name = "doctor-names-a-secret-never-stored",
	cites = { "C09-19" },
	base = "lived-in",
	only = "stub",

	retires = { "08.14", "08.15", "08.16" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.dock { autohide = true, tilesize = 48 }
		]],

		-- 2
		run "niwa apply --yes",

		-- 3 · a healthy machine passes, the expensive checks included
		run "niwa doctor --deep",

		-- 4 · the keychain holds no "never-stored", and no sealed file
		--     carries it
		given.config [[
			local niwa = require("@niwa")
			niwa.dock { autohide = true }
			local gone = niwa.secret("never-stored")
			niwa.file("~/.x", { content = niwa.render("{gone}", { gone = gone }) })
		]],

		-- 5 · doctor fails, by the secret's name
		run "niwa doctor" {
			exit = 1,
			contains = { "the secret never-stored was not found" },
		},

		-- 6 · the name is on stdout. The pseudo-terminal merges the
		--     two streams, so this step runs the same niwa on pipes
		--     and reads stdout alone. Its file lives outside the home,
		--     where no law reads it.
		sh [[niwa doctor >"$TMPDIR/doctor" 2>/dev/null
			test "$?" -eq 1 || exit 1
			grep -q 'never-stored' "$TMPDIR/doctor"]],

		-- 7 · L5 runs doctor once more after the last step and holds it
		--     to exit 0, so the scenario ends on the healthy config
		given.config [[
			local niwa = require("@niwa")
			niwa.dock { autohide = true, tilesize = 48 }
		]],
	},
}
