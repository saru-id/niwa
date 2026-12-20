--!strict
-- `--no-privileged` on a machine where the privileged work is real.
--
-- The config carries five resources of four kinds. Three of them are
-- anybody's: a file, a preference in the home, and a custom kind that
-- runs its own handler. Two need administrator rights: a preference
-- in /Library, and a custom kind that declared itself privileged.
-- Nothing on this machine is granted to niwa, which is the point.
-- What decides has to be the flag and not the rights.
--
-- Everything unprivileged lands, both privileged steps are named and
-- left, and the run exits 0: work deliberately skipped is not a
-- failure. What is left is still pending afterwards, so the flag
-- postponed the work rather than swallowing it.
return scenario {
	name = "no-privileged-skip",
	cites = { "C07-08" },
	base = "lived-in",
	only = "real",

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")

			niwa.file("~/.unprivileged", { content = "landed\n" })
			niwa.defaults("com.apple.dock", { autohide = true })

			-- Anybody's work, through a handler of the config's own.
			local marker = niwa.resource("drill.marker", {
				check = function(read, spec)
					return read.exec(`test -f $HOME/markers/{spec.name}`).code == 0
				end,
				apply = function(act, spec)
					act.exec(`mkdir -p $HOME/markers && touch $HOME/markers/{spec.name}`)
				end,
				reverse = false,
				describe = function(spec)
					return `marker {spec.name}`
				end,
			})
			marker { name = "alpha" }

			-- The same, declared privileged.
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

		-- 2 · the two that need rights are named with the lines that
		--     declared them, and named again as work left standing
		run "niwa apply --yes --no-privileged" {
			contains = {
				"2 steps need administrator rights",
				"defaults:/Library/Preferences/rs.niwa.drill:greeting (init.luau:",
				"drill.rooted:deep (init.luau:",
				"left as they are",
			},
		},

		-- 3, 4, 5 · everything anybody may do is done
		expect.file("~/.unprivileged"):contains("landed"),
		expect.file("~/markers/alpha"):exists(),
		sh [[test "$(/usr/bin/plutil -extract autohide raw -o - \
			"$HOME/Library/Preferences/com.apple.dock.plist")" = "true"]],

		-- 6, 7 · and neither privileged step happened at all
		expect.file("~/rooted-deep"):absent(),
		sh [[test ! -e /Library/Preferences/rs.niwa.drill.plist]],

		-- 8 · the work was postponed, not swallowed
		run "niwa plan" { exit = 2 },
	},
}
