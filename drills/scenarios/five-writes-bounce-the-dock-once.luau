--!strict
-- Four keys through the dock sugar and a fifth through the generic
-- verb, all in one domain. The restarts coalesce: the Dock is bounced
-- exactly once, at the end, and the preferences daemon drops its cache
-- before it, so the Dock reads the new values rather than the cached
-- ones.
return scenario {
	name = "five-writes-bounce-the-dock-once",
	cites = { "C05-01", "C05-02", "C07-22" },
	base = "lived-in",
	only = "stub",

	retires = { "04.16", "04.17", "04.17b" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.dock {
				autohide = true,
				tilesize = 48,
				apps = {},
				minimize_effect = "scale",
			}
			niwa.defaults("com.apple.dock", { orientation = "left" }, { restart = "Dock" })
		]],

		-- 2
		run "niwa apply --yes",

		-- 3 · five writes, one bounce
		expect.calls("killall Dock"):count(1),

		-- 4, 5 · and the cache was dropped once, before it
		expect.calls("killall cfprefsd"):count(1),
		expect.calls("killall cfprefsd"):before("killall Dock"),
	},
}
