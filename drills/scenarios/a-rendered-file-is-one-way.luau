--!strict
-- A rendered file cannot be pulled back into the config. The live
-- bytes hold a resolved secret, and the config holds a template, so
-- `pull` names the template and refuses rather than writing the value
-- into the repo it came from.
return scenario {
	name = "a-rendered-file-is-one-way",
	cites = { "C08-11" },
	base = "lived-in",
	only = "stub",

	retires = { "07.14b", "07.14c", "07.14d" },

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

		-- 2, 3 · the rendered file is acknowledged
		run "niwa add secret github-token" { stdin = [[hunter2]] },
		run "niwa apply --yes",

		-- 4 · and then edited by hand
		sh [[printf 'machine api.github.com login me password another-edit\n' >$HOME/.netrc]],

		-- 5 · pull refuses it, pointing at the template
		run "niwa pull --all" { contains = { "template" } },

		-- 6 · so the live edit stayed out of the repo
		expect.tree("~/.config/niwa"):lacks("another-edit"),
	},
}
