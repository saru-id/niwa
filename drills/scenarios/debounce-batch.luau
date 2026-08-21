--!strict
-- Five preferences moved inside one window, and one run of the
-- watcher.
--
-- The debounce is launchd's: the job carries ThrottleInterval 5, and
-- what that buys is the thing this scenario reads. The window is four
-- seconds because five is the throttle, so at most one start can fall
-- inside it. A watcher with no debounce would start five times there,
-- and the count launchd keeps would say so.
--
-- The machine is made quiet first. macOS rewrites its own domains
-- under ~/Library/Preferences as its daemons wake, and every one of
-- those wakes the watcher too, so a count taken over a busy stretch
-- would be counting the operating system. Two five-second windows
-- with the counter unmoved is the machine standing still; the burst
-- goes in immediately after. The waiting is patient because a guest
-- sharing a computer with another guest settles slowly, and a
-- scenario that gave up early would be measuring the host.
--
-- The domain is one nothing on the machine owns. Writing to the dock's
-- own domain makes the Dock rewrite it in turn, and those writes are
-- more changes under the watched directory: the scenario would be
-- measuring an argument between two daemons.
return scenario {
	name = "debounce-batch",
	cites = { "C08-16" },
	base = "lived-in",
	only = "real",

	steps = {
		-- 1 · a machine with no config, which is the one init runs on
		run "niwa init",

		-- 2 · wait for the machine to stand still, move five
		--     preferences inside a second, and count what launchd
		--     started
		sh [[runs() {
				launchctl print "gui/$(id -u)/rs.niwa.watcher" |
					awk '/^\truns =/{print $3}'
			}
			quiet=0
			waited=0
			last=$(runs)
			while [ "$waited" -lt 75 ]; do
				sleep 5
				waited=$((waited + 5))
				now=$(runs)
				if [ "$now" = "$last" ]; then
					quiet=$((quiet + 1))
				else
					quiet=0
				fi
				last=$now
				[ "$quiet" -ge 2 ] && break
			done
			if [ "$quiet" -lt 2 ]; then
				echo "the machine never stood still for ten seconds"
				exit 1
			fi
			for n in 1 2 3 4 5; do
				/usr/bin/defaults write com.drill.batch key -int "$n"
			done
			sleep 4
			started=$(($(runs) - last))
			echo "five changes · $started start(s) in four seconds"
			test "$started" -eq 1]],

		-- 3 · and all five landed, so the batch was a batch
		sh [[test "$(/usr/bin/defaults read com.drill.batch key)" = "5"]],
	},
}
