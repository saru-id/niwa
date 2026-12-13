--!strict
-- The stub twin of `machine-rename`. A stamp keys on the machine's id,
-- and the name beside it is only what the machine is called today.
-- The stub world answers one name, so the rename is staged from the
-- other side: the machine's own stamp is filed under an old name,
-- with the id niwa keyed it on. The next apply finds this machine's id
-- under another name and says so, naming both files to rename, rather
-- than quietly writing a second stamp.
--
-- The registry names no platform UUID here, so the id is the one niwa
-- keeps in its own state directory. The old name is found only when
-- that id is read back on a later run.
return scenario {
	name = "a-renamed-machine-is-named-not-guessed",
	cites = { "C10-06", "C10-10" },
	base = "lived-in",
	only = "stub",

	retires = { "08.17", "08.18" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.dock { autohide = true }
		]],

		-- 2 · the registry names no platform UUID
		sh [[: >"$HOME/.drill-no-platform-uuid"]],

		-- 3 · the stamp under the name the machine wears
		run "niwa apply --yes",

		-- 4 · that stamp, filed under the name the machine wore before.
		--     The id is read from the stamp niwa wrote, and it is the
		--     one niwa keeps in its state directory, not one spelled
		--     here.
		sh [[state="$HOME/.config/niwa/state"
			own=$(grep machine_id "$state/drillhost.toml" | cut -d'"' -f2)
			test -n "$own" || exit 1
			test "$own" = "$(cat "$HOME/.local/state/niwa/machine-id")" || exit 1
			rm "$state/drillhost.toml" || exit 1
			printf '%s\n' \
				"machine_id = \"$own\"" \
				'name = "oldbox"' \
				'applied = "2026-08-01T09:00:00Z"' \
				'niwa = "0.1.0"' \
				'resources = 2' \
				>"$state/oldbox.toml"]],

		-- 5 · the apply still lands, and names the old name, the new
		--     one and both files to rename
		run "niwa apply --yes" {
			contains = {
				[[this machine was "oldbox", now "drillhost": rename hosts/oldbox.luau and state/oldbox.toml to match]],
			},
		},

		-- 6 · the note is on stdout. The pseudo-terminal merges the two
		--     streams, so this step runs the same niwa on pipes and
		--     reads stdout alone. The stamp step 5 wrote under the new
		--     name goes first, so this apply starts where that one
		--     did: one stamp, under the old name, carrying this
		--     machine's id. Its file lives outside the home, where no
		--     law reads it.
		sh [[rm "$HOME/.config/niwa/state/drillhost.toml" || exit 1
			niwa apply --yes >"$TMPDIR/rename" 2>/dev/null
			test "$?" -eq 0 || exit 1
			grep -qF 'this machine was "oldbox", now "drillhost"' "$TMPDIR/rename"]],
	},
}
