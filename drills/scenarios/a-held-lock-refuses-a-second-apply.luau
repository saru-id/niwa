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

		-- 2 · a process takes the lock and keeps it. It writes its pid
		--     only once it holds the lock, and the step waits for that
		--     file, so the apply after it never races the holder. All
		--     three of its streams are redirected: a holder left on the
		--     step's pipes would hold the step open until it exits. It
		--     exits by itself after thirty seconds, so a scenario that
		--     fails before step 4 leaves no process behind for long.
		--     The wait gives up after five seconds, inside the ten a
		--     hand step may take.
		sh [[state="$HOME/.local/state/niwa"
			ready="$HOME/.drill-lock-holder"
			mkdir -p "$state" || exit 1
			/usr/bin/perl -e '
				open(my $lock, ">>", $ARGV[0]) or die;
				flock($lock, 2) or die;
				open(my $pid, ">", "$ARGV[1].new") or die;
				print $pid $$;
				close($pid);
				rename("$ARGV[1].new", $ARGV[1]) or die;
				sleep 30;
			' "$state/apply.lock" "$ready" </dev/null >/dev/null 2>&1 &
			tries=0
			while ! test -s "$ready"; do
				tries=$((tries + 1))
				test "$tries" -le 50 || exit 1
				sleep 0.1
			done]],

		-- 3 · a second taker is refused, by the lock's name
		run "niwa apply --yes" { exit = 1, contains = { "apply.lock" } },

		-- 4 · the holder dies without letting go. The step waits until
		--     the process is gone, because a kill only asks.
		sh [[pid=$(cat "$HOME/.drill-lock-holder") || exit 1
			kill -9 "$pid" || exit 1
			tries=0
			while kill -0 "$pid" 2>/dev/null; do
				tries=$((tries + 1))
				test "$tries" -le 50 || exit 1
				sleep 0.1
			done
			rm -f "$HOME/.drill-lock-holder"]],

		-- 5, 6 · the lock freed itself, and the file is still there
		run "niwa apply --yes",
		expect.file("~/.local/state/niwa/apply.lock"):exists(),
	},
}
