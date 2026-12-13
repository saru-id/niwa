--!strict
-- An unattended apply refuses a config tree somebody edited and did not
-- commit, and says so. `--dirty` is how a person says they mean it.
-- The config repository is real: the machine's own git reads it, so
-- the tree is dirty because git says it is.
return scenario {
	name = "a-dirty-tree-refuses-unattended-apply",
	cites = { "C07-04", "C10-09" },
	base = "lived-in",
	only = "stub",

	retires = { "08.19", "08.19b", "08.20" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.zshrc", { content = "export EDITOR=nvim\n" })
		]],

		-- 2 · the config is committed, the way a person keeps it
		sh [[cd "$HOME/.config/niwa" || exit 1
			git init -q || exit 1
			git add -A || exit 1
			git commit -qm config]],

		-- 3
		run "niwa apply --yes",

		-- 4 · an edit nobody committed
		sh [[echo "-- an uncommitted edit" >>"$HOME/.config/niwa/init.luau"]],

		-- 5 · unattended, the apply refuses and names the tree
		run "niwa apply --yes" { exit = 1, contains = { "uncommitted" } },

		-- 6 · the refusal is on stderr. The pseudo-terminal merges the
		--     two streams, so this step runs the same niwa on pipes and
		--     reads stderr alone. Its file lives outside the home,
		--     where no law reads it.
		sh [[niwa apply --yes >/dev/null 2>"$TMPDIR/dirty-refusal"
			test "$?" -eq 1 || exit 1
			grep -q "uncommitted" "$TMPDIR/dirty-refusal"]],

		-- 7 · --dirty says the person means it
		run "niwa apply --yes --dirty",
	},
}
