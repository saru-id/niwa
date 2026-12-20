--!strict
-- `apply --verify` re-checks everything after the work is done. A kind
-- whose check can never be true is the one thing that pass exists to
-- catch, and the report names the resource and the file it was
-- declared in.
return scenario {
	name = "verify-names-what-will-not-converge",
	cites = { "C09-07" },
	base = "lived-in",
	only = "stub",

	retires = { "13.16", "13.17" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			local defiant = niwa.resource("drill.defiant", {
				check = function(read, spec)
					return false
				end,
				apply = function(act, spec)
				end,
				reverse = false,
				describe = function(spec)
					return `defiant {spec.name}`
				end,
			})
			defiant { name = "gremlin" }
		]],

		-- 2 · the verify pass fails, and says what refused to converge
		run "niwa apply --yes --verify" {
			exit = 1,
			snapshot = "the-resource-that-never-converges",
		},
	},
}
