--!strict
-- A declared Homebrew service, started by the real Homebrew and run
-- by the real launchd.
--
-- The stub world proves the order: the formula is installed before the
-- service is started, and what niwa reads back is the plist Homebrew
-- wrote rather than a list verb. What it cannot prove is that any of
-- it works. Here brew fetches a real bottle, writes a real plist into
-- ~/Library/LaunchAgents, and launchd runs the server; the undo stops
-- it and takes the plist away with it.
--
-- redis is the formula because it is the pool's service formula.
-- Nothing else in this scenario depends on which server it is.
--
-- The drill image pins its recipe and its base, not a version of
-- Homebrew. Current Homebrew names the plist and the launchd label
-- `sh.brew.redis`, and an older one names both `homebrew.mxcl.redis`.
-- niwa accepts either, so steps 6, 7, 11 and 12 accept either too.
-- One path is all `expect.file` names, so those steps are shell
-- checks.
--
-- The bottle is fetched by the scenario's own hand first. `brew
-- uninstall` does not clear Homebrew's download cache, so an undo
-- leaves the bottle in ~/Library/Caches/Homebrew, and a law would read
-- that as work the undo did not take back. Fetching before the mark
-- puts the download where it belongs: on the machine this scenario
-- started from.
return scenario {
	name = "brew-service",
	cites = { "C03-20", "C05-08", "C05-19" },
	base = "lived-in",
	only = "real",

	steps = {
		-- 1 · the bottle, and the metadata brew writes on the way to
		--     it, before any of this is niwa's doing
		sh [[brew fetch redis >/dev/null]],

		-- 2
		given.config [[
			local niwa = require("@niwa")
			niwa.brew.service "redis"
		]],

		-- 3
		run "niwa apply --yes",

		-- 4, 5 · the implied formula, then the service
		expect.calls("brew install redis"):count(1),
		expect.calls("brew install redis"):before("brew services start redis"),

		-- 6 · Homebrew's own plist is the receipt niwa reads back
		sh [[test -f "$HOME/Library/LaunchAgents/sh.brew.redis.plist" ||
			test -f "$HOME/Library/LaunchAgents/homebrew.mxcl.redis.plist"]],

		-- 7 · and the server is running, which is the half of this
		--     claim no fixture can answer
		sh [[launchctl print "gui/$(id -u)/sh.brew.redis" 2>/dev/null |
			grep -q "state = running" ||
			launchctl print "gui/$(id -u)/homebrew.mxcl.redis" |
			grep -q "state = running"]],

		-- 8 · the machine matches the declaration, read from the
		--     receipt and the plist the real Homebrew wrote
		run "niwa plan",

		-- 9
		run "niwa undo --yes",

		-- 10
		expect.calls("brew services stop redis"):count(1),

		-- 11, 12 · the plist is unregistered under either name, and
		--          launchd lets go of either label
		sh [[test ! -e "$HOME/Library/LaunchAgents/sh.brew.redis.plist" &&
			test ! -e "$HOME/Library/LaunchAgents/homebrew.mxcl.redis.plist"]],
		sh [[! launchctl print "gui/$(id -u)/sh.brew.redis" >/dev/null 2>&1 &&
			! launchctl print "gui/$(id -u)/homebrew.mxcl.redis" >/dev/null 2>&1]],
	},
}
