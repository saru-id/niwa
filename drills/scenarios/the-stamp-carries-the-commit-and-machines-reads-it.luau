--!strict
-- An apply leaves one stamp in the config repository, under the
-- machine's name. It carries the time, the resource count and the
-- commit the config stood at. The stamp lives under state/, which the
-- dirty check leaves out, so it never blocks the next unattended
-- apply. `machines` reads the fleet from the stamps alone: this
-- machine wears the cursor, and another machine's stamp reads by its
-- age.
--
-- The registry names no platform UUID here, so niwa keys the stamp on
-- the id it keeps in its own state directory. The cursor is found only
-- when that id is read back on a later run, so the scenario holds the
-- id to persisting between runs.
return scenario {
	name = "the-stamp-carries-the-commit-and-machines-reads-it",
	cites = { "C10-06", "C10-07" },
	base = "lived-in",
	only = "stub",

	retires = { "08.1", "08.2", "08.3", "08.4", "08.5", "08.6", "08.7", "08.8" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.dock { autohide = true, tilesize = 48 }
		]],

		-- 2 · the registry names no platform UUID, and the config is
		--     committed, the way a person keeps it
		sh [[: >"$HOME/.drill-no-platform-uuid" || exit 1
			cd "$HOME/.config/niwa" || exit 1
			git init -q || exit 1
			git add -A || exit 1
			git commit -qm config]],

		-- 3
		run "niwa apply --yes",

		-- 4, 5, 6, 7 · the stamp is a file under the machine's name,
		--     and it names a commit. Step 9 holds that commit to the
		--     config's head.
		expect.file("~/.config/niwa/state/drillhost.toml"):contains([[name = "drillhost"]]),
		expect.file("~/.config/niwa/state/drillhost.toml"):contains("applied = "),
		expect.file("~/.config/niwa/state/drillhost.toml"):contains("resources = 2"),
		expect.file("~/.config/niwa/state/drillhost.toml"):contains([[config = "]]),

		-- 8 · the stamp the first apply left does not dirty the tree.
		--     Nothing stands between the two applies, so L1 holds this
		--     one to changing nothing the first did not.
		run "niwa apply --yes",

		-- 9 · the commit the stamp names is the config's head, and the
		--     id it keys on is the one niwa keeps in its state
		--     directory. Both are read here, after the second apply,
		--     because a hand step between the two applies would part
		--     them. No commit lands between the two, and the first
		--     apply wrote the id file the second one read.
		sh [[stamp="$HOME/.config/niwa/state/drillhost.toml"
			head=$(git -C "$HOME/.config/niwa" rev-parse --short HEAD) || exit 1
			test -n "$head" || exit 1
			grep -qx "config = \"$head\"" "$stamp" || exit 1
			id=$(cat "$HOME/.local/state/niwa/machine-id") || exit 1
			test -n "$id" || exit 1
			grep -qx "machine_id = \"$id\"" "$stamp"]],

		-- 10 · another machine's stamp, three weeks behind the clock.
		--      The age is read when machines runs, which is after this
		--      step, so it only grows: it reads in weeks for a week.
		sh [[applied=$(/bin/date -u -v-3w +%Y-%m-%dT%H:%M:%SZ) || exit 1
			printf '%s\n' \
				'machine_id = "0000-ANOTHER-MACHINE-0000"' \
				'name = "workbox"' \
				"applied = \"$applied\"" \
				'niwa = "0.1.0"' \
				'resources = 5' \
				>"$HOME/.config/niwa/state/workbox.toml"]],

		-- 11 · this machine wears the cursor, and the other one reads
		--      by its age
		run "niwa machines" {
			contains = {
				"* drillhost",
				"workbox     applied 3w ago",
			},
		},

		-- 12 · the fleet is on stdout. The pseudo-terminal merges the
		--      two streams, so this step runs the same niwa on pipes
		--      and reads stdout alone. Its file lives outside the
		--      home, where no law reads it.
		sh [[niwa machines >"$TMPDIR/machines" 2>/dev/null
			test "$?" -eq 0 || exit 1
			grep -q '^ *\* drillhost' "$TMPDIR/machines" || exit 1
			grep -q 'workbox.*3w ago' "$TMPDIR/machines"]],
	},
}
