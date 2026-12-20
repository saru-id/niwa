--!strict
-- alpha pins a release and pushes the lock. Then upstream publishes a
-- newer release, and beta clones the config and applies it. beta does
-- not install the newer release. Its apply refuses, names both
-- versions and the command that moves the pin, downloads nothing, and
-- leaves the lock as it came.
--
-- This holds one half of the claim: a moved upstream is never followed
-- silently. niwa reads the latest release to find the asset it
-- downloads, so once upstream has moved on, beta refuses and does not
-- install the pinned release either.
--
-- Upstream serves the release before the newest while the marker in
-- the remotes directory stands, and the newest once a hand step takes
-- it away. Both machines share the remotes directory, so the marker
-- is upstream for both. The config moves between them by git in hand
-- steps.
--
-- beta applies twice, and both applies refuse. The first is a run
-- step, so the ledger keeps its calls and the count after it can fail.
-- The ledger drops every call a hand step's niwa makes. The second
-- runs by hand on pipes, because the refusal is a claim about stderr
-- and a run step reads its terminal, where the two streams merge. Its
-- files live outside the home, where no law reads them.
return scenario {
	name = "a-moved-upstream-is-refused-not-followed",
	cites = { "C10-02" },
	base = "lived-in",
	only = "stub",

	machines = { "alpha", "beta" },

	steps = {
		on "alpha" {
			-- 1 · upstream serves the release one back
			sh [[touch "$NIWA_DRILL_REMOTES/.drill-previous-release"]],

			-- 2
			given.config [[
				local niwa = require("@niwa")
				niwa.github_release { repo = "drills/fd", bin = "fd" }
			]],

			-- 3, 4 · alpha pins the release upstream serves
			run "niwa update",
			expect.file("~/.config/niwa/niwa.lock"):contains('version = "9.9.8"'),

			-- 5 · the config and its lock go upstream
			sh [[upstream="$NIWA_DRILL_REMOTES/drills/config.git"
				mkdir -p "$upstream" || exit 1
				git -C "$upstream" init -q --bare || exit 1
				cd "$HOME/.config/niwa" || exit 1
				git init -q -b main || exit 1
				git add -A || exit 1
				git commit -qm config || exit 1
				git remote add origin https://github.com/drills/config || exit 1
				git push -q -u origin main]],

			-- 6 · upstream publishes the newer release
			sh [[rm "$NIWA_DRILL_REMOTES/.drill-previous-release"]],
		},

		on "beta" {
			-- 7
			sh [[git clone -q https://github.com/drills/config "$HOME/.config/niwa"]],

			-- 8 · the apply refuses, naming both versions and the
			--     command that moves the pin
			run "niwa apply --yes" {
				exit = 1,
				contains = {
					"upstream now serves 9.9.9, the lock pins 9.9.8",
					"niwa update drills/fd",
				},
			},

			-- 9 · it downloaded nothing
			expect.calls("curl -fsSL --output"):count(0),

			-- 10 · the same refusal is on stderr
			sh [[niwa apply --yes >"$TMPDIR/refused" 2>"$TMPDIR/refused-err"
				test "$?" -eq 1 || exit 1
				grep -qF 'upstream now serves 9.9.9, the lock pins 9.9.8' "$TMPDIR/refused-err" || exit 1
				grep -qF 'niwa update drills/fd' "$TMPDIR/refused-err"]],

			-- 11 · nothing was installed
			expect.file("~/.local/bin/fd"):absent(),

			-- 12, 13 · the lock is the one beta cloned, byte for byte
			expect.file("~/.config/niwa/niwa.lock"):contains('version = "9.9.8"'),
			sh [[cd "$HOME/.config/niwa" || exit 1
				git diff --quiet HEAD -- niwa.lock || exit 1
				test -z "$(git status --porcelain -- niwa.lock)"]],
		},
	},
}
