--!strict
-- A config that names what only upstream can say waits on `update` to
-- pin it. A release and a mise toolchain with no pin, not yet on the
-- machine, plan as pending. Neither is on this machine yet.
-- A shared module with no pin cannot be planned at all, because its
-- declarations are upstream, so the plan refuses with the fix named.
-- update resolves all three into the lock: the release by version and
-- digest, the toolchain by the version mise answered, and the module
-- by its ref and commit. A second update has nothing to move. apply
-- then installs exactly what the lock says, and the machine reads
-- converged.
--
-- The drill read the refusal on stderr and the second update on
-- stdout, so both run on pipes by hand. Their files live outside the
-- home, where no law reads them.
return scenario {
	name = "an-unlocked-config-refuses-until-update",
	cites = { "C05-10", "C05-11", "C10-01", "C10-03", "C10-11" },
	base = "lived-in",
	only = "stub",

	retires = {
		"09.1",
		"09.2",
		"09.3",
		"09.4",
		"09.5",
		"09.6",
		"09.7",
		"09.8",
		"09.9",
		"09.10",
		"09.11",
		"09.12",
	},

	steps = {
		-- 1 · upstream holds the shared module at the tag the config
		--     names. git rewrites https://github.com/ to the remotes
		--     directory, so this is the repository niwa clones.
		sh [[repo="$NIWA_DRILL_REMOTES/drills/niwa-shared.git"
			mkdir -p "$repo" || exit 1
			git -C "$repo" init -q || exit 1
			printf '%s\n' 'local niwa = require("@niwa")' \
				'niwa.file("~/.from-shared-module", { content = "shared\n" })' \
				>"$repo/init.luau" || exit 1
			git -C "$repo" add -A || exit 1
			git -C "$repo" commit -qm module || exit 1
			git -C "$repo" tag v1]],

		-- 2
		given.config [[
			local niwa = require("@niwa")
			niwa.github_release { repo = "drills/fd", bin = "fd" }
			niwa.mise.tool { node = "lts" }
			niwa.use("github:drills/niwa-shared@v1")
		]],

		-- 3 · 09.1, 09.2 · the module is not resolved, and the plan
		--     refuses on stderr with the fix
		sh [[niwa plan >"$TMPDIR/unlocked" 2>"$TMPDIR/unlocked-err"
			test "$?" -eq 1 || exit 1
			grep -q "niwa-shared@v1 is not resolved" "$TMPDIR/unlocked-err" || exit 1
			grep -q "niwa update" "$TMPDIR/unlocked-err"]],

		-- 4 · 09.3
		run "niwa update",

		-- 5 · 09.4 · the release by version and the digest of the bytes
		--     upstream served
		expect.file("~/.config/niwa/niwa.lock"):contains(
			'[github_release."drills/fd"]\nversion = "9.9.9"\nsha256 = "6cf275eb3d7256529f5ff408440294569e4e5867f29da02d8baf17e69a5e9c32"'
		),

		-- 6 · 09.5 · the version mise answered for the spec
		expect.file("~/.config/niwa/niwa.lock"):contains('[mise.node]\nversion = "1.0.0"'),

		-- 7, 8 · 09.6 · the module by its ref and the commit upstream
		--        holds at that ref
		expect.file("~/.config/niwa/niwa.lock"):contains(
			'[use."github:drills/niwa-shared"]\nref = "v1"\ncommit = "'
		),
		sh [[commit=$(git -C "$NIWA_DRILL_REMOTES/drills/niwa-shared.git" rev-parse --short 'v1^{commit}') || exit 1
			grep -qF "commit = \"$commit\"" "$HOME/.config/niwa/niwa.lock"]],

		-- 9 · 09.7 · read on stdout
		sh [[niwa update >"$TMPDIR/again" 2>/dev/null
			test "$?" -eq 0 || exit 1
			grep -q "nothing to update" "$TMPDIR/again"]],

		-- 10 · 09.8
		run "niwa apply --yes",

		-- 11 · 09.9
		sh [[test -x "$HOME/.local/bin/fd"]],

		-- 12 · 09.10 · the request names the locked version, not the
		--      spec
		expect.calls("mise use --global node@1.0.0"):count(1),

		-- 13 · 09.11 · what the shared module declared landed
		expect.file("~/.from-shared-module"):contains("shared"),

		-- 14 · 09.12
		run "niwa plan",
	},
}
