--!strict
-- A directory source fans out into one file per source file. When a
-- person edits one of them by hand, the pull writes back that file and
-- no other: the sibling's source keeps its own bytes.
return scenario {
	name = "a-directory-source-pulls-one-file",
	cites = { "C08-12" },
	base = "lived-in",
	only = "stub",

	-- Written to take over drill 06's checks 06.14f and 06.14g.
	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.tools/", { source = "@self/files/tools/" })
		]],

		-- 2 · the two source files
		sh [[tools="$HOME/.config/niwa/files/tools"
			mkdir -p "$tools" || exit 1
			printf 'one\n' >"$tools/alpha" || exit 1
			printf 'two\n' >"$tools/beta"]],

		-- 3, 4, 5 · the directory fans out
		run "niwa apply --yes",
		expect.file("~/.tools/alpha"):contains("one"),
		expect.file("~/.tools/beta"):contains("two"),

		-- 6 · a person edits one of the two
		sh [[printf 'one edited\n' >"$HOME/.tools/alpha"]],

		-- 7, 8, 9 · the edited file comes home, and the sibling's source
		--           still holds the one line it held
		run "niwa pull --all",
		expect.file("~/.config/niwa/files/tools/alpha"):contains("one edited"),
		sh [[grep -qx two "$HOME/.config/niwa/files/tools/beta"]],
	},
}
