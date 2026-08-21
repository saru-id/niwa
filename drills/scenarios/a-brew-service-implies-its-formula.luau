--!strict
-- Declaring a Homebrew service declares the formula behind it. The
-- formula is installed first, the service is started after it, and
-- what niwa reads back is the plist Homebrew wrote, never a list verb.
-- Undo stops the service again.
return scenario {
	name = "a-brew-service-implies-its-formula",
	cites = { "C03-20", "C05-19" },
	base = "lived-in",
	only = "stub",

	retires = { "04.10", "04.11", "04.12", "04.13", "04.14", "04.15" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.brew.service "redis"
		]],

		-- 2 · a machine with Homebrew on it has the rooms brew fills,
		--     and one with any agent on it has launchd's own folder
		sh [[mkdir -p "$HOMEBREW_PREFIX/Cellar" "$HOMEBREW_PREFIX/Caskroom" \
			"$HOME/Library/LaunchAgents"]],

		-- 3
		run "niwa apply --yes",

		-- 4, 5 · the implied formula, then the service
		expect.calls("brew install redis"):count(1),
		expect.calls("brew install redis"):before("brew services start redis"),

		-- 6 · Homebrew's own plist is the receipt niwa reads back
		expect.file("~/Library/LaunchAgents/homebrew.mxcl.redis.plist"):exists(),

		-- 7
		run "niwa plan",

		-- 8, 9 · undo stops the service it started
		run "niwa undo --yes",
		expect.calls("brew services stop redis"):count(1),
	},
}
