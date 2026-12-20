--!strict
-- What this version does about privileged work, attended, on a
-- machine where the rights are real.
--
-- The claim the matrix carries is that privileged steps are listed
-- with their sources and asked about once, at the top. Half of that
-- is here and half of it does not exist yet: there is no elevation in
-- niwa at this version and no password prompt anywhere in it, so
-- nothing here can prove a prompt, and this scenario never pretends
-- one happened. C07-07 stays open with that written beside it.
--
-- What it does prove is the listing and the order, read off a real
-- terminal. The two privileged steps are named with the lines that
-- declared them, one of them a custom kind that declared itself
-- privileged, and both are on the screen before the one question the
-- run asks. Then the run goes ahead with the rights the person
-- running it has: the custom step lands, and the step that needs an
-- administrator fails plainly and says which file it could not write.
--
-- Nothing on this machine is granted to niwa. The failure is the
-- honest end of an attended privileged apply at this version, and the
-- run exits 1 saying what it reached.
return scenario {
	name = "privileged-prompt-once",
	cites = { "C05-26", "C07-07" },
	base = "lived-in",
	only = "real",

	steps = {
		-- 1 · one resource anybody may lay, then the two that need an
		--     administrator, in the order the run will reach them
		given.config [[
			local niwa = require("@niwa")

			niwa.file("~/.attended", { content = "landed\n" })

			local rooted = niwa.resource("drill.rooted", {
				check = function(read, spec)
					return read.exec(`test -f $HOME/rooted-{spec.name}`).code == 0
				end,
				apply = function(act, spec)
					act.exec(`touch $HOME/rooted-{spec.name}`)
				end,
				reverse = false,
				describe = function(spec)
					return `rooted {spec.name}`
				end,
				privileged = true,
			})
			rooted { name = "deep" }

			niwa.defaults("/Library/Preferences/rs.niwa.drill", { greeting = "hello" })
		]],

		-- 2 · the terminal reads the list, then the question. Nothing
		--     between them asks for a password, because nothing in
		--     this version can.
		run "niwa apply" {
			exit = 1,
			tty = {
				expect "2 steps need administrator rights",
				expect "drill.rooted:deep (init.luau:",
				expect "defaults:/Library/Preferences/rs.niwa.drill:greeting (init.luau:",
				expect "apply 3 changes? [y/N]",
				send "y",
			},
			contains = { "Permission denied" },
			lacks = { "assword" },
		},

		-- 3, 4 · what the person's own rights reached
		expect.file("~/.attended"):contains("landed"),
		expect.file("~/rooted-deep"):exists(),

		-- 5 · and what they did not
		sh [[test ! -e /Library/Preferences/rs.niwa.drill.plist]],
	},
}
