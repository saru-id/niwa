--!strict
-- A formula niwa installed goes out of the config, and it stays on the
-- machine until a person says otherwise. `pull --all` stages and stops
-- there, so it names the removal and leaves it to the walk. In the
-- walk, accepting the removal uninstalls the formula and leaves the
-- declared one alone.
--
-- The same formula then comes back by hand and is proposed. The
-- question goes to stderr, so a stdout taken to a file holds the
-- proposal and no question. A skipped proposal returns on the next
-- pull. A never is kept in the journal, and the pull after it has
-- nothing to say.
return scenario {
	name = "an-orphan-formula-is-offered-not-taken",
	cites = { "C03-03", "C03-09", "C03-23", "C08-02", "C08-07", "C08-08", "C08-09", "C08-10" },
	base = "lived-in",
	only = "stub",

	retires = { "06.12", "06.12b", "06.13", "06.14", "06.14b", "06.14c", "06.14d", "06.14e" },

	steps = {
		-- 1, 2
		given.config [[
			local niwa = require("@niwa")
			niwa.brew.formula { "fd" }
		]],
		run "niwa apply --yes",

		-- 3 · a formula a person installed by hand, and declared
		sh [[mkdir -p "$HOMEBREW_PREFIX/Cellar/htop/3.0.0" || exit 1
			echo '{"installed_on_request":true}' \
				>"$HOMEBREW_PREFIX/Cellar/htop/3.0.0/INSTALL_RECEIPT.json"]],

		-- 4 · the formula niwa installed goes out of the config
		given.config [[
			local niwa = require("@niwa")
			niwa.brew.formula { "htop" }
		]],

		-- 5, 6 · staging names the removal on stdout and does not take
		--        it. The drill read stdout alone, so this pull runs on
		--        pipes by hand. Its file lives outside the home, where
		--        no law reads it.
		sh [[niwa pull --all >"$TMPDIR/staged" 2>/dev/null
			test "$?" -eq 0 || exit 1
			grep -q "interactive" "$TMPDIR/staged"]],
		sh [[test -d "$HOMEBREW_PREFIX/Cellar/fd"]],

		-- 7 · the walk asks, and a person accepts
		run "niwa pull" {
			tty = {
				expect "brew.formula:fd is no longer declared · accepting removes it",
				expect "[a]pply  [e]dit  [n]ever  [s]kip ",
				send "a",
			},
		},

		-- 8, 9 · the orphan is uninstalled and the declared formula
		--        stays
		expect.calls("brew uninstall fd"):count(1),
		sh [[test ! -d "$HOMEBREW_PREFIX/Cellar/fd" || exit 1
			test -d "$HOMEBREW_PREFIX/Cellar/htop"]],

		-- 10 · the same formula comes back by hand
		sh [[mkdir -p "$HOMEBREW_PREFIX/Cellar/fd/9.0.0" || exit 1
			echo '{"installed_on_request":true}' \
				>"$HOMEBREW_PREFIX/Cellar/fd/9.0.0/INSTALL_RECEIPT.json"]],

		-- 11 · the question goes to stderr. The pseudo-terminal merges
		--      the two streams, so this step runs the walk the way
		--      the drill did: a terminal on stdin through script, and
		--      each stream to a file of its own. stdout holds the
		--      proposal and no question, and stderr holds the
		--      question. The answer is a skip, which changes nothing
		--      on the machine.
		--
		--      The answer goes in once the question is on stderr, and
		--      the input stays open until stdout says the walk is
		--      over: script ends niwa's input when its own ends, and
		--      an input that ended first would answer nothing. Each
		--      wait reads its file every twentieth of a second. The two
		--      share one deadline on the clock, at most six seconds
		--      after the first read, so together they give up inside
		--      the ten a hand step may take. The files live outside
		--      the home, where no law reads them.
		sh [[out="$TMPDIR/pull-stdout"
			err="$TMPDIR/pull-stderr"
			deadline=$(($(/bin/date +%s) + 6))
			holds() {
				until grep -q "$1" "$2" 2>/dev/null; do
					test "$(/bin/date +%s)" -lt "$deadline" || return 1
					sleep 0.05
				done
			}
			{ holds "a.pply" "$err" && printf 's\n' && holds "nothing staged" "$out"; } |
				/usr/bin/script -q /dev/null \
				/bin/sh -c 'niwa pull >"$TMPDIR/pull-stdout" 2>"$TMPDIR/pull-stderr"'
			grep -q "a.pply" "$err" || exit 1
			grep -q "fd" "$out" || exit 1
			! grep -q "a.pply" "$out"]],

		-- 12 · the skipped proposal returns. An end of file answers
		--      nothing.
		run "niwa pull" {
			tty = {
				expect "brew: fd",
				expect "[a]pply  [e]dit  [n]ever  [s]kip ",
				send "\4",
			},
		},

		-- 13, 14 · a never is kept in the journal, proposal and all
		run "niwa pull" {
			tty = {
				expect "brew: fd",
				expect "[a]pply  [e]dit  [n]ever  [s]kip ",
				send "n",
			},
		},
		expect.file("~/.local/state/niwa/journal.json"):contains("add:brew.formula:fd"),

		-- 15 · and the proposal is not made again
		run "niwa pull" { contains = { "nothing to pull" }, lacks = { "fd" } },
	},
}
