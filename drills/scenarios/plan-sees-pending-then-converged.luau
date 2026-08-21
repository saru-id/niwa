--!strict
-- A config declares one file and two dock keys. plan sees the pending
-- work and touches nothing; once the machine matches by hand it reads
-- converged; drift one dock key and it is pending again, with the
-- drifted value still drifted.
--
-- Nothing here applies anything. Every change to the machine is the
-- scenario's own hand, which is what makes the third plan a reading of
-- a machine niwa never wrote.
return scenario {
	name = "plan-sees-pending-then-converged",
	cites = { "C03-01", "C03-05", "C03-08", "C07-25", "X-03" },
	base = "lived-in",
	only = "stub",

	retires = { "01.1", "01.2", "01.3", "01.4", "01.5", "01.6" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.zshrc", { source = "@self/files/zshrc" })
			niwa.dock { autohide = true, tilesize = 48 }
		]],

		-- 2 · the file the declaration sources from
		sh [[mkdir -p $HOME/.config/niwa/files &&
			printf 'export EDITOR=nvim\n' >$HOME/.config/niwa/files/zshrc]],

		-- 3 · a fresh machine has pending work
		run "niwa plan" { exit = 2 },

		-- 4, 5 · and the plan left it exactly as it found it
		expect.file("~/.zshrc"):absent(),
		expect.file("~/.local/state/niwa/journal.json"):absent(),

		-- 6 · make both declarations true by hand
		sh [[printf 'export EDITOR=nvim\n' >$HOME/.zshrc &&
			mkdir -p $HOME/Library/Preferences &&
			printf '%s\n' \
				'<?xml version="1.0" encoding="UTF-8"?>' \
				'<plist version="1.0"><dict>' \
				'<key>autohide</key><true/>' \
				'<key>tilesize</key><integer>48</integer>' \
				'</dict></plist>' \
				>$HOME/Library/Preferences/com.apple.dock.plist]],

		-- 7 · a machine that matches the config is converged
		run "niwa plan",

		-- 8 · drift one key of the two
		sh [[printf '%s\n' \
				'<?xml version="1.0" encoding="UTF-8"?>' \
				'<plist version="1.0"><dict>' \
				'<key>autohide</key><false/>' \
				'<key>tilesize</key><integer>48</integer>' \
				'</dict></plist>' \
				>$HOME/Library/Preferences/com.apple.dock.plist]],

		-- 9 · one drifted key is pending again
		run "niwa plan" { exit = 2 },

		-- 10 · and plan repaired nothing
		expect.file("~/Library/Preferences/com.apple.dock.plist"):contains("<false/>"),
	},
}
