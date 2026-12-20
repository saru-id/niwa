--!strict
-- A tag is the one fact a person writes rather than reads. It lives
-- beside the journal, one name to a line, and only letters, digits, -
-- and _ make one. Set before an apply, it rides along in the stamp.
-- A config branch on it lands on the next apply. history then tells
-- the two applies apart and names the one undo reaches.
--
-- The drill kept its config in git. An apply writes the stamp and its
-- tags whether or not the config is a repository. Only the stamp's
-- commit and its dirty flag read the repository. Without one the
-- stamp names no commit and calls the tree clean, and no check here
-- reads either.
--
-- The drill read these verbs' stdout, so the verbs whose words it read
-- run on pipes by hand and read stdout alone. Their files live outside
-- the home, where no law reads them.
return scenario {
	name = "a-tag-picks-the-branch-and-rides-the-stamp",
	cites = { "C05-27", "C05-29", "C09-03", "C09-06", "C11-05" },
	base = "lived-in",
	only = "stub",

	retires = {
		"11.16",
		"11.17",
		"11.18",
		"11.19",
		"11.22",
		"11.24",
		"11.25",
		"11.26",
		"11.27",
		"11.28",
	},

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.untagged", { content = "always" })
		]],

		-- 2 · 11.16
		sh [[niwa tag >"$TMPDIR/no-tags" 2>/dev/null
			test "$?" -eq 0 || exit 1
			grep -q "no tags" "$TMPDIR/no-tags"]],

		-- 3 · 11.17
		run "niwa tag work",

		-- 4 · 11.18 · the tag is a whole line beside the journal
		sh [[grep -qx work "$HOME/.local/state/niwa/tags"]],

		-- 5 · 11.19 · a name with spaces is refused. A run step splits
		--     its command on spaces and takes no quotes, so the name
		--     reaches niwa as one argument only by hand.
		sh [[niwa tag "not a tag" >/dev/null 2>&1
			test "$?" -eq 1]],

		-- 6
		run "niwa apply --yes",

		-- 7 · 11.22
		expect.file("~/.config/niwa/state/drillhost.toml"):contains('tags = ["work"]'),

		-- 8
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.untagged", { content = "always" })
			if niwa.machine.tags.work then
				niwa.file("~/.tagged", { content = "yes" })
			end
		]],

		-- 9
		run "niwa apply --yes",

		-- 10 · 11.24
		sh [[grep -qx yes "$HOME/.tagged"]],

		-- 11, 12 · 11.25
		run "niwa tag work --remove",
		expect.file("~/.local/state/niwa/tags"):lacks("work"),

		-- 13 · 11.26, 11.27, 11.28 · two applies changed something, and
		--      undo reaches the newer one
		sh [[niwa history >"$TMPDIR/history" 2>/dev/null
			test "$?" -eq 0 || exit 1
			grep -q "#2 .*undo reaches this one" "$TMPDIR/history" || exit 1
			grep -q "#1 " "$TMPDIR/history"]],
	},
}
