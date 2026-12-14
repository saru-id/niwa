--!strict
-- One config, two machines. alpha writes the config, pins it with
-- `update`, commits the lock beside it, applies, and pushes. beta
-- never runs `update`. It clones what alpha pushed, and its apply
-- installs from that lock: the lock comes through the apply byte for
-- byte, and the binary on beta is the bytes the lock pins. Each
-- machine pushes the stamp its apply left, and once alpha pulls,
-- `machines` reads both.
--
-- The same script makes the same machine. After its apply, alpha
-- writes a record of every path the config declares into the remotes
-- directory: the release's binary and the one file, each by its digest
-- and its permission bits. After its own apply, beta writes the same
-- record of its own paths and holds it to alpha's byte for byte. So
-- beta's bytes and bits are alpha's, path by path, and not only the
-- bytes a lock or a needle names.
--
-- The config moves between the machines the way a person moves it, by
-- git in hand steps, through a repository upstream. Upstream is the
-- remotes directory both machines share. The pushes are ordered, so
-- each one is a fast-forward of the one before it.
return scenario {
	name = "two-machines-converge",
	cites = { "C01-02", "C10-07" },
	base = "lived-in",
	only = "stub",

	machines = { "alpha", "beta" },

	steps = {
		on "alpha" {
			-- 1
			given.config [[
				local niwa = require("@niwa")
				niwa.github_release { repo = "drills/fd", bin = "fd" }
				niwa.file("~/.fleet", { content = "one config, two machines\n" })
			]],

			-- 2
			run "niwa update",

			-- 3 · the config and its lock go upstream
			sh [[upstream="$NIWA_DRILL_REMOTES/drills/config.git"
				mkdir -p "$upstream" || exit 1
				git -C "$upstream" init -q --bare || exit 1
				cd "$HOME/.config/niwa" || exit 1
				git init -q -b main || exit 1
				git add -A || exit 1
				git commit -qm config || exit 1
				git remote add origin https://github.com/drills/config || exit 1
				git push -q -u origin main]],

			-- 4
			run "niwa apply --yes",

			-- 5 · what alpha holds at each declared path, by digest and
			--     by bits
			sh [[cd "$HOME" || exit 1
				/usr/bin/shasum -a 256 .local/bin/fd .fleet >"$NIWA_DRILL_REMOTES/alpha.record" || exit 1
				/usr/bin/stat -f '%Lp %N' .local/bin/fd .fleet >>"$NIWA_DRILL_REMOTES/alpha.record"]],

			-- 6 · alpha's stamp goes upstream
			sh [[cd "$HOME/.config/niwa" || exit 1
				git add state || exit 1
				git commit -qm "alpha applied" || exit 1
				git push -q]],
		},

		on "beta" {
			-- 7
			sh [[git clone -q https://github.com/drills/config "$HOME/.config/niwa"]],

			-- 8
			run "niwa apply --yes",

			-- 9 · beta holds alpha's bytes and bits at every declared path
			sh [[cd "$HOME" || exit 1
				/usr/bin/shasum -a 256 .local/bin/fd .fleet >"$TMPDIR/beta.record" || exit 1
				/usr/bin/stat -f '%Lp %N' .local/bin/fd .fleet >>"$TMPDIR/beta.record" || exit 1
				/usr/bin/cmp -s "$NIWA_DRILL_REMOTES/alpha.record" "$TMPDIR/beta.record"]],

			-- 10 · the lock beta applied from records the release by
			--     version and digest, and it came from alpha
			expect.file("~/.config/niwa/niwa.lock"):contains(
				'[github_release."drills/fd"]\nversion = "9.9.9"\nsha256 = "'
			),

			-- 11 · the apply left the lock byte for byte as beta cloned
			--     it, and the binary is the bytes that lock pins
			sh [[cd "$HOME/.config/niwa" || exit 1
				git diff --quiet HEAD -- niwa.lock || exit 1
				test -z "$(git status --porcelain -- niwa.lock)" || exit 1
				sum=$(/usr/bin/shasum -a 256 "$HOME/.local/bin/fd") || exit 1
				grep -qx "sha256 = \"${sum%% *}\"" niwa.lock]],

			-- 12 · beta is the machine the script declares
			run "niwa plan",

			-- 13 · beta's stamp goes upstream, on top of alpha's
			sh [[cd "$HOME/.config/niwa" || exit 1
				git add state || exit 1
				git commit -qm "beta applied" || exit 1
				git push -q]],
		},

		on "alpha" {
			-- 14
			sh [[git -C "$HOME/.config/niwa" pull -q --ff-only]],

			-- 15 · the fleet reads from the two stamps alone. alpha wears
			--      the cursor. Each stamp names the commit its machine
			--      applied, and each push after it is a commit that
			--      machine trails: alpha by its own stamp and beta's,
			--      beta by its own. The fleet is on stdout, so this runs
			--      on pipes and reads stdout. Its files live outside the
			--      home, where no law reads them.
			sh [[niwa machines >"$TMPDIR/machines" 2>"$TMPDIR/machines-err"
				test "$?" -eq 0 || exit 1
				test ! -s "$TMPDIR/machines-err" || exit 1
				test "$(grep -c 'applied' "$TMPDIR/machines")" -eq 2 || exit 1
				grep -q '^\* alpha .*(2 behind)' "$TMPDIR/machines" || exit 1
				grep -q '^  beta .*(1 behind)' "$TMPDIR/machines"]],
		},
	},
}
