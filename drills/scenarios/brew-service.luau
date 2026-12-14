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
		expect.file("~/Library/LaunchAgents/homebrew.mxcl.redis.plist"):exists(),

		-- 7 · and the server is running, which is the half of this
		--     claim no fixture can answer
		sh [[launchctl print "gui/$(id -u)/homebrew.mxcl.redis" |
			grep -q "state = running"]],

		-- 8 · the machine matches the declaration, read from the
		--     receipt and the plist the real Homebrew wrote
		run "niwa plan",

		-- 9
		run "niwa undo --yes",

		-- 10
		expect.calls("brew services stop redis"):count(1),

		-- 11, 12 · the plist is unregistered and launchd lets it go
		expect.file("~/Library/LaunchAgents/homebrew.mxcl.redis.plist"):absent(),
		sh [[! launchctl print "gui/$(id -u)/homebrew.mxcl.redis" >/dev/null 2>&1]],
	},
}
