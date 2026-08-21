--!strict
-- The environment every drill machine runs niwa under.
--
-- This file names no tool and holds no invocation, so nothing on a
-- machine links to it. It is here because a knob is the same kind of
-- claim an entry is: a piece of niwa the drills depend on, cited, and
-- held to the same freeze test. A knob whose cite stops resolving is
-- a red gate.
--
-- A knob with a `value` is set on every machine. A knob without one
-- is set only by the scenarios that name it in their own header,
-- because no one number suits every machine.
--
-- Every knob here is for the testing tiers. niwa's own documentation
-- names none of them, and nothing outside these tiers sets one.
return contract {
	tool = "knobs",

	knobs = {
		-- Every child of niwa is on a deadline, and a batch install is
		-- allowed thirty minutes. A scenario that proves niwa survives
		-- a wedged tool has to be able to wait it out, so five seconds
		-- stands in for the real clock.
		knob {
			name = "NIWA_DEADLINE_CAP",
			cite = "src/util/proc.rs:NIWA_DEADLINE_CAP",
			value = "5s",
		},

		-- The seconds between progress lines on a run that has no
		-- terminal. A scenario drives a real pseudo-terminal, so it
		-- reads the redrawn line instead; zero is here so a piped run
		-- inside a scenario would still say something.
		knob {
			name = "NIWA_PROGRESS_EVERY",
			cite = "src/verbs/apply.rs:NIWA_PROGRESS_EVERY",
			value = "0",
		},

		-- The clock a config's own code runs on. It has no value here
		-- because it cannot have one: a scenario that proves an
		-- installer outlives this clock needs it under a second, and a
		-- scenario that plans two hundred resources needs all ten of
		-- its default seconds. Each scenario that shortens it says so
		-- in its own header.
		knob {
			name = "NIWA_SCRIPT_CAP",
			cite = "src/luau/mod.rs:NIWA_SCRIPT_CAP",
		},
	},
}
