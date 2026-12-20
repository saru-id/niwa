--!strict
-- Three kinds the config defines itself. Each runs its own check on
-- the plan pass and its own apply on the execute pass, and the plan
-- speaks the words its own describe returns. --no-privileged lands two
-- and leaves the third alone. The journal names the irreversible ones,
-- undo says so and touches neither, and a full apply reaches the
-- privileged kind.
--
-- The order is load bearing. The second apply reruns nothing, so the
-- machine before it is the machine after it, and the undo that follows
-- reverses that second apply and finds nothing to take back. An undo
-- placed straight after the first apply would be asked to reverse two
-- irreversible resources, and L2 would read the marker and the
-- register entry it left as work undone.
return scenario {
	name = "custom-kinds-through-their-handlers",
	cites = {
		"C03-21",
		"C05-24",
		"C05-25",
		"C05-26",
		"C07-08",
		"C07-19",
		"C09-05",
	},
	base = "lived-in",
	only = "stub",

	retires = {
		"13.1",
		"13.2",
		"13.3",
		"13.4",
		"13.5",
		"13.6",
		"13.7",
		"13.8",
		"13.9",
		"13.10",
		"13.11",
		"13.12",
		"13.13",
		"13.14",
	},

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")

			-- A marker kind: a file is there, or it is not.
			local marker = niwa.resource("drill.marker", {
				check = function(read, spec)
					return read.exec(`test -f $HOME/markers/{spec.name}`).code == 0
				end,
				apply = function(act, spec)
					act.exec(`mkdir -p $HOME/markers && touch $HOME/markers/{spec.name}`)
				end,
				reverse = function(act, spec)
					act.exec(`rm -f $HOME/markers/{spec.name}`)
				end,
				describe = function(spec)
					return `marker {spec.name}`
				end,
			})
			marker { name = "alpha" }

			-- A content kind: the declared word appears in a register
			-- file, read through stdout.
			local entry = niwa.resource("drill.entry", {
				check = function(read, spec)
					return read.exec("cat $HOME/register 2>/dev/null").stdout
						:find(spec.name, 1, true) ~= nil
				end,
				apply = function(act, spec)
					act.exec(`echo {spec.name} >>$HOME/register`)
				end,
				reverse = false,
				describe = function(spec)
					return `register entry {spec.name}`
				end,
			})
			entry { name = "omega" }

			-- A privileged kind: skipped whole under --no-privileged.
			local rooted = niwa.resource("drill.rooted", {
				check = function(read, spec)
					return read.exec(`test -f $HOME/rooted-{spec.name}`).code == 0
				end,
				apply = function(act, spec)
					act.exec(`touch $HOME/rooted-{spec.name}`)
				end,
				reverse = false,
				describe = function(spec)
					return `rooted {spec.name}`
				end,
				privileged = true,
			})
			rooted { name = "deep" }
		]],

		-- 2 · the plan runs each kind's own check and speaks its own words
		run "niwa plan" { exit = 2, snapshot = "the-kinds-speak-their-own-words" },

		-- 3, 4 · and the plan pass laid none of their effects
		expect.file("~/markers"):absent(),
		expect.file("~/register"):absent(),

		-- 5 · two land through their handlers, the privileged one waits
		run "niwa apply --yes --no-privileged",

		-- 6, 7, 8
		expect.file("~/markers/alpha"):exists(),
		expect.file("~/register"):contains("omega"),
		expect.file("~/rooted-deep"):absent(),

		-- 9, 10 · the journal names the irreversible changes
		expect.file("~/.local/state/niwa/journal.json"):contains("marker alpha"),
		expect.file("~/.local/state/niwa/journal.json"):contains("register entry omega"),

		-- 11 · the second apply reruns nothing
		run "niwa apply --yes --no-privileged",

		-- 12 · so the register was not appended twice
		expect.file("~/register"):lacks("omega\nomega"),

		-- 13 · undo names what it cannot take back
		run "niwa undo --yes" { snapshot = "undo-names-the-irreversible" },

		-- 14, 15 · and touched neither resource
		expect.file("~/markers/alpha"):exists(),
		expect.file("~/register"):contains("omega"),

		-- 16, 17 · a full apply reaches the privileged kind
		run "niwa apply --yes",
		expect.file("~/rooted-deep"):exists(),
	},
}
