--!strict
-- A once body runs on the first apply and never again. Undo takes back
-- the file declared beside it, names the once and the command inside
-- it as what it cannot take back, and leaves both where they are. The
-- marker stays in the journal, which is why the next apply does not
-- run the body again.
return scenario {
	name = "a-once-runs-once-and-undo-leaves-it",
	cites = { "C05-30", "C09-05" },
	base = "lived-in",
	only = "stub",

	retires = { "02.19b", "02.19c", "02.19d" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.once("mark-once", function()
				niwa.run("echo ran >>$HOME/.once-log")
			end)
			niwa.file("~/.beside-once", { content = "beside\n" })
		]],

		-- 2
		run "niwa apply --yes",

		-- 3 · the body ran once. This step also parts the apply from
		--     the undo, so L2 does not pair them: the log the body
		--     wrote outlives the undo, which C09-05 says it must, and L2
		--     would read it as left over. Without this step L2 is red.
		sh [[test "$(wc -l <"$HOME/.once-log" | tr -d ' ')" = 1]],

		-- 4
		run "niwa undo --yes" { snapshot = "undo-names-what-it-cannot-take-back" },

		-- 5, 6, 7 · the file went back, and what the once did stayed
		expect.file("~/.beside-once"):absent(),
		expect.file("~/.once-log"):exists(),
		expect.file("~/.local/state/niwa/journal.json"):contains("once:mark-once"),

		-- 8
		run "niwa apply --yes",

		-- 9, 10 · the file came back, and the body did not run again
		expect.file("~/.beside-once"):exists(),
		sh [[test "$(wc -l <"$HOME/.once-log" | tr -d ' ')" = 1]],
	},
}
