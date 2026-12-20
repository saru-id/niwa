--!strict
-- One apply at a time. The lock is a kernel flock on a file a live
-- descriptor holds. While another process holds it, apply refuses and
-- names the lock. Once the holder is killed the lock is free again by
-- itself: the file stays, and no person has to remove it.
return scenario {
	name = "a-held-lock-refuses-a-second-apply",
	cites = { "C07-20" },
	base = "lived-in",
	only = "stub",

	retires = { "02.13", "02.13b", "02.13c", "02.13d" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.zshrc", { content = "export EDITOR=nvim\n" })
		]],

		-- 2 · a process takes the lock and keeps it. It touches the ready
		--     file only once it holds the lock, and the step waits for
		--     that file, so the apply after it never races the holder.
		--     All three of its streams are redirected: a holder left on
		--     the step's pipes would hold the step open until the
		--     step's deadline killed it.
		--     It exits by itself after thirty seconds, so a scenario
		--     that fails before step 5 leaves no process behind for
		--     long. The wait gives up after eight seconds, which leaves
		--     a loaded machine room inside the ten a hand step may take.
		sh [[state="$HOME/.local/state/niwa"
			ready="$HOME/.drill-lock-holder"
			mkdir -p "$state" || exit 1
			/usr/bin/perl -e '
				open(my $lock, ">>", $ARGV[0]) or die;
				flock($lock, 2) or die;
				open(my $ready, ">", $ARGV[1]) or die;
				close($ready);
				sleep 30;
			' "$state/apply.lock" "$ready" </dev/null >/dev/null 2>&1 &
			tries=0
			while ! test -e "$ready"; do
				tries=$((tries + 1))
				test "$tries" -le 80 || exit 1
				sleep 0.1
			done]],

		-- 3 · a second taker is refused, by the lock's name
		run "niwa apply --yes" { exit = 1, contains = { "apply.lock" } },

		-- 4 · the refusal is on stderr. The pseudo-terminal merges the
		--     two streams, so this step runs the same niwa on pipes and
		--     reads stderr alone. Its file lives outside the home,
		--     where no law reads it.
		sh [[niwa apply --yes >/dev/null 2>"$TMPDIR/lock-refusal"
			test "$?" -eq 1 || exit 1
			grep -q "apply.lock" "$TMPDIR/lock-refusal"]],

		-- 5 · the holder dies without letting go. It is found by the
		--     ready path on its command line, which names this
		--     machine's home and no other process, so a holder that
		--     already exited leaves no reused pid to kill. The step
		--     waits until the process is gone, because a kill only
		--     asks.
		sh [[ready="$HOME/.drill-lock-holder"
			pkill -9 -f "$ready" || exit 1
			tries=0
			while pgrep -f "$ready" >/dev/null; do
				tries=$((tries + 1))
				test "$tries" -le 50 || exit 1
				sleep 0.1
			done
			rm -f "$ready"]],

		-- 6 · the lock freed itself
		run "niwa apply --yes",

		-- 7 · the lock file is still there, so no person removed it
		sh [[test -f "$HOME/.local/state/niwa/apply.lock"]],
	},
}
