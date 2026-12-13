--!strict
-- Plain `niwa` answers in one screen. With no terminal on stdin, it
-- is the screen alone: the headline, what would change, and no keys,
-- because nobody is there to press one. On a terminal a key is read in either case, so
-- an uppercase H still opens history, and a ticked manual step leaves
-- the waiting line.
--
-- The drill ran these on the starter config init wrote. The screen is
-- the same plan, survey and status pass whatever wrote the config, so
-- the config here is written by hand. init also leaves the watcher's
-- plist, which the stub world's launchd never answers for, and the
-- doctor the laws inject would call that unhealthy.
return scenario {
	name = "the-dashboard-piped-and-ticked",
	cites = { "C12-13" },
	base = "lived-in",
	only = "stub",

	retires = { "11.12", "11.13", "11.14", "11.15", "11.23b", "11.23c", "11.23d" },

	steps = {
		-- 1 · two resources, because the drill's headline needle reads
		--     the plural
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.dashboard", { content = "one\n" })
			niwa.file("~/.dashboard-too", { content = "two\n" })
		]],

		-- 2 · 11.12, 11.13, 11.14, 11.15 · the step reads no input, so
		--     stdin is no terminal, and niwa prints no key line. The
		--     screen goes to stdout. The drill read only stdout for the
		--     key line, but the key line is a prompt and prompts go to
		--     stderr, so both streams are read for it. The stderr file
		--     must exist, or the grep would read nothing and pass.
		sh [[niwa >"$TMPDIR/piped" 2>"$TMPDIR/piped-err"
			test "$?" -eq 0 || exit 1
			grep -q "niwa · drillhost · .* resources" "$TMPDIR/piped" || exit 1
			grep -q "would change" "$TMPDIR/piped" || exit 1
			! grep -qF '[q]uit' "$TMPDIR/piped" || exit 1
			test -f "$TMPDIR/piped-err" || exit 1
			! grep -qF '[q]uit' "$TMPDIR/piped-err"]],

		-- 3
		run "niwa apply --yes",

		-- 4 · 11.23b
		run "niwa" {
			tty = {
				expect "[a]pply  [p]lan  [r]eview  [u]pdate  [h]istory  [q]uit ",
				send "H",
				expect "undo reaches",
			},
		},

		-- 5
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.dashboard", { content = "one\n" })
			niwa.file("~/.dashboard-too", { content = "two\n" })
			niwa.manual { "Point the domain at the new box" }
		]],

		-- 6, 7 · 11.23c
		run "niwa" {
			tty = {
				expect "[a]pply  [p]lan  [r]eview  [t]ick  [u]pdate  [h]istory  [q]uit ",
				send "t",
				expect "1 · Point the domain at the new box",
				expect "which one is done? (a number, or enter to cancel) ",
				send "1",
			},
		},
		expect.file("~/.local/state/niwa/journal.json"):contains("Point the domain"),

		-- 8 · 11.23d
		run "niwa" {
			tty = {
				expect "[a]pply  [p]lan  [r]eview  [u]pdate  [h]istory  [q]uit ",
				send "q",
			},
			lacks = { "manual step" },
		},
	},
}
