--!strict
-- A run sees one consistent world. The config asks whether a path
-- exists before it declares the kind that creates it, and asks again
-- at the bottom of the script. The answer must be the same both times,
-- even on the execute pass where the file did arrive in between.
--
-- The assertion lives in the config, so a memoisation that broke would
-- stop the script and fail the apply rather than the step after it.
return scenario {
	name = "custom-queries-are-memoised",
	cites = { "C03-21", "C05-28" },
	base = "lived-in",
	only = "stub",

	retires = { "13.15" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			local before = niwa.exists("~/.memo-probe")
			local probe = niwa.resource("drill.probe", {
				check = function(read, spec)
					return read.exec("test -f $HOME/.memo-probe").code == 0
				end,
				apply = function(act, spec)
					act.exec("touch $HOME/.memo-probe")
				end,
				reverse = false,
				describe = function(spec)
					return `probe {spec.name}`
				end,
			})
			probe { name = "one" }
			assert(niwa.exists("~/.memo-probe") == before,
				"the run must see one consistent world")
		]],

		-- 2 · the apply's own effect stays invisible to this run
		run "niwa apply --yes",

		-- 3 · and it did land
		expect.file("~/.memo-probe"):exists(),
	},
}
