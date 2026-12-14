--!strict
-- The watcher, loaded by init and woken by a preference that moved.
--
-- This is the half of the watcher no fixture can hold: launchd takes
-- the job, notices a file under ~/Library/Preferences change, and
-- starts `niwa check --notify` inside seconds. What the scenario reads
-- is the record that run leaves on disk, never a screen. A
-- notification is a courtesy posted to a window server, and whether
-- one appeared is the manual tier's forever.
--
-- The baseline is that record. `check --notify` surveys the machine
-- and writes down what each declared domain looks like now, so a
-- baseline that came back after the hand moved a key is the watcher
-- having run, and the key inside it is the watcher having seen that
-- key. The file is removed first so that nothing older can answer.
--
-- The baseline is read after the uninstall, and the order is the
-- point. A loaded watcher wakes whenever macOS rewrites one of its
-- own preference domains, which is often, and each waking rewrites
-- that file. A step that only asks the machine questions must find
-- the machine standing still, so the asking waits until the agent is
-- gone and the file is the last thing it wrote.
--
-- The preference stays where the hand put it, which is the other half
-- of the row: the watcher notifies and never applies.
return scenario {
	name = "watcher-fires",
	cites = { "C08-01", "C08-14", "C13-01" },
	base = "lived-in",
	only = "real",

	steps = {
		-- 1 · a machine with no config, which is the one init runs on
		run "niwa init",

		-- 2 · launchd holds the job, and the job is the whole watcher:
		--     this same binary, told to check and to notify
		sh [[launchctl print "gui/$(id -u)/rs.niwa.watcher" |
			grep -q -- "--notify"]],

		-- 3 · and launchd registered the stream that wakes it
		sh [[launchctl print "gui/$(id -u)/rs.niwa.watcher" |
			grep -q "com.apple.launchd.WatchPaths"]],

		-- 4 · a declared preference, so a hand that moves it is drift
		given.config [[
			local niwa = require("@niwa")
			niwa.defaults("com.apple.dock", { autohide = true })
		]],

		-- 5 · the config repo is init's, and this is an edit inside
		--     it that nobody committed
		run "niwa apply --yes --dirty",

		-- 6 · nothing the watcher has not written itself
		sh [[rm -f "$HOME/.local/state/niwa/baseline.json"]],

		-- 7 · the hand moves the key, and launchd answers. Two
		--     minutes is the step's own deadline; the design says
		--     seconds, and every reading has been four.
		sh [[/usr/bin/defaults write com.apple.dock autohide -bool false
			waited=0
			while [ "$waited" -lt 60 ]; do
				[ -f "$HOME/.local/state/niwa/baseline.json" ] && exit 0
				sleep 2
				waited=$((waited + 2))
			done
			exit 1]],

		-- 8 · the key is where the hand put it: the watcher notifies,
		--     and applying is somebody's decision
		sh [[test "$(/usr/bin/defaults read com.apple.dock autohide)" = "0"]],

		-- 9
		run "niwa uninstall",

		-- 10, 11 · the agent is gone and launchd holds nothing of niwa
		expect.file("~/Library/LaunchAgents/rs.niwa.watcher.plist"):absent(),
		sh [[! launchctl list | grep -q rs.niwa]],

		-- 12 · and the record the woken run left names the key that
		--      moved. It outlives the uninstall, which keeps what a
		--      person may still want to read.
		expect.file("~/.local/state/niwa/baseline.json"):contains("autohide"),
	},
}
