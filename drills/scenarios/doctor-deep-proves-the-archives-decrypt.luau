--!strict
-- A safety net you cannot verify is a decoration. `doctor` reads the
-- archives; `--deep` pays for opening every sealed one, which is the
-- only way to learn that an archive would not give the bytes back.
return scenario {
	name = "doctor-deep-proves-the-archives-decrypt",
	cites = { "C09-12" },
	base = "lived-in",
	only = "stub",

	retires = { "07.14e", "07.14f" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			local token = niwa.secret("github-token")
			niwa.file("~/.netrc", {
				content = niwa.render("machine api.github.com login me password {token}",
				                      { token = token }),
				mode = "600",
			})
		]],

		-- 2, 3
		run "niwa add secret github-token" { stdin = [[hunter2]] },
		run "niwa apply --yes",

		-- 4, 5 · a hand edit, displaced by force, is a sealed archive
		sh [[printf 'machine api.github.com login me password my-hand-edit\n' >$HOME/.netrc]],
		run "niwa apply --yes --force",

		-- 6 · which opens
		run "niwa doctor --deep",

		-- 7 · one that will not
		sh [[printf 'age-encryption.org/v1\ngarbage\n' \
			>"$HOME/.local/state/niwa/archive/file:~_s.netrc/deadbeef"]],

		-- 8 · is what --deep is for
		run "niwa doctor --deep" { exit = 1 },

		-- 9 · and the machine is whole again for the laws
		sh [[rm -f "$HOME/.local/state/niwa/archive/file:~_s.netrc/deadbeef"]],
	},
}
