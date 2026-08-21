--!strict
-- /etc/hosts on a machine where it is the real one.
--
-- The declaration is here at this version and the writing is not.
-- `niwa.hosts` validates, takes one identity per entry and counts, and
-- then answers that it did not look: the provider behind it is not
-- written, and the plan says so in the same words it uses for every
-- other resource nothing can check yet.
--
-- What that makes worth a machine is the file. /etc/hosts is shared
-- with everything else on a Mac, the stub world's is a fixture the
-- runner made, and a claim that niwa leaves it alone can only be read
-- where leaving it alone means something. The runner's mark walks
-- /etc/hosts by name for this reason; this scenario also copies it
-- aside and compares, so the report names the file rather than a
-- diff.
--
-- The scenario grants no rights at all. There is nothing to grant:
-- niwa writes nothing here, so a chown would only hide that.
return scenario {
	name = "etc-hosts",
	cites = { "C05-14" },
	base = "lived-in",
	only = "real",

	steps = {
		-- 1 · the file as the machine came with it
		sh [[cp /etc/hosts "$HOME/.hosts-as-it-was"]],

		-- 2 · two entries, which are two identities
		given.config [[
			local niwa = require("@niwa")
			niwa.hosts {
				["dev.test"] = "127.0.0.1",
				["api.test"] = "127.0.0.1",
			}
		]],

		-- 3 · counted apart, and answered for honestly
		run "niwa plan" {
			contains = { "2 resources", "not yet checkable in this build" },
		},

		-- 4
		run "niwa apply --yes",

		-- 5 · and the file is the one the machine came with
		sh [[cmp -s /etc/hosts "$HOME/.hosts-as-it-was"]],
	},
}
