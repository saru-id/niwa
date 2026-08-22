--!strict
-- One preference surface over two kinds of domain, read on a machine
-- where both are real.
--
-- The stub world answers preferences out of a directory the runner
-- made, so "any domain, user or /Library" is a claim it cannot test:
-- both domains are the same fixture there. Here the user domain is
-- the one macOS keeps in the home and the managed domain is a file in
-- /Library/Preferences that root owns, and niwa reads and writes each
-- the way that domain allows.
--
-- What this version cannot do is write the managed one. niwa has no
-- elevation, and macOS protects /Library/Preferences itself: root can
-- put a file there, but nothing can hand the directory to a user, so
-- the temporary file every atomic write needs cannot be made. The
-- scenario says that out loud rather than around it. The declaration
-- is read, the difference is named with its source, the step is
-- listed as one needing administrator rights, and the file on disk is
-- exactly as root left it.
--
-- The setup writes the managed domain with sudo. That is the runner's
-- own hand, granted by the image for setup and nothing else; niwa is
-- never elevated in any scenario here.
return scenario {
	name = "library-defaults",
	cites = { "C05-02" },
	base = "lived-in",
	only = "real",

	steps = {
		-- 1 · a managed domain, put there the way an administrator
		--     would put one
		sh [[sudo -n /usr/bin/defaults write \
			/Library/Preferences/rs.niwa.drill greeting hello]],

		-- 2 · and declared as it stands
		given.config [[
			local niwa = require("@niwa")
			niwa.defaults("/Library/Preferences/rs.niwa.drill", { greeting = "hello" })
		]],

		-- 3 · niwa read the real managed domain and found the machine
		--     already saying what the config says
		run "niwa plan",

		-- 4 · one surface, two domains, and one of them moves
		given.config [[
			local niwa = require("@niwa")
			niwa.defaults("com.apple.dock", { autohide = true })
			niwa.defaults("/Library/Preferences/rs.niwa.drill", { greeting = "goodbye" })
		]],

		-- 5 · the plan names the key and what it would become
		run "niwa plan" {
			exit = 2,
			contains = { "hello → goodbye" },
		},

		-- 6 · the user domain lands; the managed one is listed with
		--     the line that declared it and left alone
		run "niwa apply --yes --no-privileged" {
			contains = {
				"1 step needs administrator rights",
				"and was left as it is",
				"defaults:/Library/Preferences/rs.niwa.drill:greeting (init.luau:",
			},
		},

		-- 7 · what landed in the home. The value is read out of the
		--     file rather than printed as a whole, because how a
		--     plist prints a boolean is this macOS's business and
		--     differs between the guest and the computer running the
		--     drills.
		sh [[test "$(/usr/bin/plutil -extract autohide raw -o - \
			"$HOME/Library/Preferences/com.apple.dock.plist")" = "true"]],

		-- 8 · and what did not land in /Library
		sh [[test "$(/usr/bin/plutil -extract greeting raw -o - \
			/Library/Preferences/rs.niwa.drill.plist)" = "hello"]],
	},
}
