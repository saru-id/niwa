--!strict
-- The unattended converge, which is niwa's own dogfood: a declared
-- agent whose program is niwa, applying the config with nobody
-- watching. launchd runs it on its own clock, in its own environment,
-- with no terminal anywhere, and the machine comes back.
--
-- The watcher is on the machine the whole time, and the first half of
-- this scenario is about what it does not do. A hand takes a declared
-- file away, a preference is moved so launchd wakes the watcher, and
-- the file stays gone: the watcher reads and notifies, and applying is
-- somebody's decision. Only then is the converging agent declared.
--
-- The config is committed before each unattended apply, because an
-- apply nobody watched refuses a tree somebody was still editing.
-- That refusal is the reason the commits are here and not tidiness.
--
-- The agent is booted out before the last reading. It fires every
-- minute, and both a step that only asks and the laws after the last
-- step need a machine nothing else is writing to; an agent still
-- applying underneath either would be a second hand on the machine.
return scenario {
	name = "unattended-converge",
	cites = { "C08-15", "C11-02" },
	base = "lived-in",
	only = "real",

	steps = {
		-- 1 · a machine with no config, which is the one init runs on
		run "niwa init",

		-- 2
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.converged", { content = "declared\n" })
		]],

		-- 3
		sh [[git -C "$HOME/.config/niwa" add -A &&
			git -C "$HOME/.config/niwa" \
				-c user.email=drill@niwa.rs -c user.name=drill \
				commit -q -m "the machine's own config"]],

		-- 4
		run "niwa apply --yes",

		-- 5
		expect.file("~/.converged"):exists(),

		-- 6 · a hand undoes the declaration, a preference wakes the
		--     watcher, and what the watcher does about it is nothing
		sh [[rm -f "$HOME/.converged" "$HOME/.local/state/niwa/baseline.json"
			/usr/bin/defaults write com.drill.converge poke -int 1
			waited=0
			while [ "$waited" -lt 60 ]; do
				[ -f "$HOME/.local/state/niwa/baseline.json" ] && break
				sleep 2
				waited=$((waited + 2))
			done
			if [ ! -f "$HOME/.local/state/niwa/baseline.json" ]; then
				echo "the watcher never woke"
				exit 1
			fi
			test ! -e "$HOME/.converged"]],

		-- 7 · now the agent that does converge
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.converged", { content = "declared\n" })
			niwa.service {
				label    = "rs.niwa.drill.converge",
				program  = { "~/.local/bin/niwa", "apply", "--yes", "--no-privileged" },
				interval = "1m",
			}
		]],

		-- 8
		sh [[git -C "$HOME/.config/niwa" add -A &&
			git -C "$HOME/.config/niwa" \
				-c user.email=drill@niwa.rs -c user.name=drill \
				commit -q -m "converge on a clock"]],

		-- 9
		run "niwa apply --yes",

		-- 10 · launchd holds an agent whose program is this niwa,
		--      told to apply and to leave the privileged work alone
		sh [[launchctl print "gui/$(id -u)/rs.niwa.drill.converge" |
			grep -q -- "--no-privileged"]],

		-- 11 · the hand takes the file again, and nobody is asked
		--      anything. The clock is a minute; a hundred seconds is
		--      that plus the run.
		sh [[rm -f "$HOME/.converged"
			waited=0
			while [ "$waited" -lt 100 ]; do
				[ -f "$HOME/.converged" ] && exit 0
				sleep 2
				waited=$((waited + 2))
			done
			echo "the agent never converged the machine"
			exit 1]],

		-- 12 · the agent goes before anything only asks the machine
		--      questions. It applies every minute, and a step that
		--      asks has to find the machine standing still; the laws
		--      after the last step need the same.
		sh [[launchctl bootout "gui/$(id -u)/rs.niwa.drill.converge"]],

		-- 13
		expect.file("~/.converged"):contains("declared"),
	},
}
