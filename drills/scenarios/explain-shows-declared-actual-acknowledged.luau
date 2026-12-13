--!strict
-- `explain` prints the model for one identity: what is declared and
-- where, what the machine holds, and what niwa last applied. A target
-- that names two identities fails and offers both by name rather than
-- guessing which one was meant.
return scenario {
	name = "explain-shows-declared-actual-acknowledged",
	cites = { "C03-24" },
	base = "lived-in",
	only = "stub",

	retires = { "08.9", "08.10", "08.11", "08.12", "08.13", "08.13b" },

	steps = {
		-- 1 · the dock line is line 2 of init.luau
		given.config [[
			local niwa = require("@niwa")
			niwa.dock { autohide = true, tilesize = 48 }
		]],

		-- 2
		run "niwa apply --yes",

		-- 3 · one identity, all three states
		run "niwa explain dock.autohide" {
			contains = {
				"declared     true    init.luau:2",
				"actual       true",
				"acknowledged true",
			},
		},

		-- 4 · the model is on stdout. The pseudo-terminal merges the
		--     two streams, so this step runs the same niwa on pipes
		--     and reads stdout alone. Its file lives outside the home,
		--     where no law reads it.
		sh [[niwa explain dock.autohide >"$TMPDIR/explain" 2>/dev/null
			test "$?" -eq 0 || exit 1
			grep -q 'declared' "$TMPDIR/explain" || exit 1
			grep -q 'init.luau:2' "$TMPDIR/explain" || exit 1
			grep -q 'actual' "$TMPDIR/explain" || exit 1
			grep -q 'acknowledged' "$TMPDIR/explain"]],

		-- 5 · two identities match, so nothing is guessed
		run "niwa explain dock" {
			exit = 1,
			contains = {
				"defaults:com.apple.dock:autohide",
				"defaults:com.apple.dock:tilesize",
			},
		},

		-- 6 · and both candidates are on stdout
		sh [[niwa explain dock >"$TMPDIR/ambiguous" 2>/dev/null
			test "$?" -eq 1 || exit 1
			grep -q 'defaults:com.apple.dock:autohide' "$TMPDIR/ambiguous" || exit 1
			grep -q 'defaults:com.apple.dock:tilesize' "$TMPDIR/ambiguous"]],
	},
}
