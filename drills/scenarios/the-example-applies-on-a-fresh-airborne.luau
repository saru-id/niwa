--!strict
-- The example config is the acceptance suite. It is the repository a
-- person reads first: every feature of the API in one config. On a
-- fresh machine named airborne it checks clean, pins its versions,
-- applies everything that needs no administrator, and a second apply
-- with --verify moves nothing.
--
-- The config is the fixture itself, laid whole. Its shared module is
-- a repository upstream, laid by hand. The token the netrc renders
-- goes in through `niwa add secret`, so the keychain this world keeps
-- for every scenario stays as it is.
--
-- The registry names no platform UUID here, as it named none in the
-- shell drill. niwa keys the stamp on the id it keeps in its state
-- directory.
--
-- What /Library holds is the developer's own disk, so the plan after
-- the apply reads the real /Library/Preferences. A domain there is
-- pending wherever its plist does not already hold the module's value:
-- the firewall's is, on a disk with no firewall plist. The rosetta run
-- is pending only where rosetta is absent. The plan read is never held
-- to the rosetta line either way. --no-privileged leaves all of them
-- as they are, and the run never reaches softwareupdate. On a disk
-- where every /Library value already holds and rosetta stands, nothing
-- is pending, the plan exits 0, and step 9 is red, as the shell drill
-- was.
--
-- The release asset this world serves is a bare binary. The unpack of
-- a tarball is held by the cargo test
-- `a_release_tarball_installs_the_binary_it_holds` in tests/output.rs.
--
-- The hand steps that read the first apply stand between the first
-- apply and the second, so L1 cannot pair those two. The ledger holds
-- the second apply to the calls it may not make, and a third apply
-- stands next to the second for L1 to judge.
return scenario {
	name = "the-example-applies-on-a-fresh-airborne",
	cites = {
		"C01-01",
		"C01-02",
		"C01-03",
		"C03-04",
		"C04-03",
		"C04-06",
		"C05-02",
		"C05-04",
		"C05-06",
		"C05-12",
		"C05-13",
		"C05-14",
		"C05-15",
		"C05-30",
		"C07-07",
		"C07-08",
		"C07-24",
		"C09-05",
		"C09-07",
		"C10-11",
		"C13-15",
	},
	base = "lived-in",
	only = "stub",
	machines = { "airborne" },

	retires = {
		"10.1",
		"10.2",
		"10.3",
		"10.4",
		"10.4a",
		"10.4b",
		"10.4c",
		"10.5",
		"10.6",
		"10.7",
		"10.8",
		"10.9",
		"10.10",
		"10.11",
		"10.12",
		"10.13",
		"10.13b",
		"10.14",
		"10.15",
		"10.16",
		"10.17",
		"10.18",
		"10.19",
		"10.20",
		"10.21",
	},

	steps = {
		-- 1
		given.fixture "example",

		-- 2 · the registry names no platform UUID. Upstream holds the
		--     shared module at the tag the config names, and the config
		--     is committed, the way a person keeps it.
		sh [[: >"$HOME/.drill-no-platform-uuid" || exit 1
			repo="$NIWA_DRILL_REMOTES/stefan/niwa-rust.git"
			mkdir -p "$repo" || exit 1
			git -C "$repo" init -q || exit 1
			printf '%s\n' 'local niwa = require("@niwa")' \
				'niwa.file("~/.from-niwa-rust", { content = "shared module\n" })' \
				>"$repo/init.luau" || exit 1
			git -C "$repo" add -A || exit 1
			git -C "$repo" commit -qm module || exit 1
			git -C "$repo" tag v1 || exit 1
			cd "$HOME/.config/niwa" || exit 1
			git init -q || exit 1
			git add -A || exit 1
			git commit -qm example]],

		-- 3 · the token, sealed into the repository
		run "niwa add secret github-token" { stdin = [[gh-token-value]] },

		-- 4 · 10.1
		run "niwa check",

		-- 5 · 10.2
		run "niwa update",

		-- 6 · the lock and the sealed token are committed
		sh [[cd "$HOME/.config/niwa" || exit 1
			git add -A || exit 1
			git commit -qm lock]],

		-- 7 · 10.3
		run "niwa plan" { exit = 2 },

		-- 8 · 10.4
		run "niwa apply --yes --no-privileged",

		-- 9 · 10.4a, 10.4b, 10.4c · the plan on pipes, read on stdout
		--     alone. Pending work remains, a /Library domain is part of
		--     it, and nothing the apply could do is left.
		sh [[niwa plan >"$TMPDIR/pending" 2>"$TMPDIR/pending-err"
			test "$?" -eq 2 || exit 1
			grep -qF '/Library/Preferences/' "$TMPDIR/pending" || exit 1
			! grep -Eq 'zshrc|starship|ghostty|netrc|brew\.formula|brew\.cask|npm:|mise:|service:|lazygit|com\.apple\.dock|com\.apple\.finder|nvim' "$TMPDIR/pending"]],

		-- 10 · 10.5 · both shell files are the repository's bytes
		sh [[cmp -s "$HOME/.zshrc" "$HOME/.config/niwa/files/zshrc" || exit 1
			cmp -s "$HOME/.config/starship.toml" "$HOME/.config/niwa/files/starship.toml"]],

		-- 11 · 10.6 · a link, and into the repository
		sh [[test -L "$HOME/.config/nvim" || exit 1
			test "$(readlink "$HOME/.config/nvim")" = "$HOME/.config/niwa/files/nvim"]],

		-- 12, 13 · 10.7 · the token the keychain did not hold, from
		--          the sealed file, owner-only
		expect.file("~/.netrc"):contains("machine api.github.com login stefan password gh-token-value"),
		expect.file("~/.netrc"):mode("600"),

		-- 14 · 10.8 · the host file's autohide wins over the module's
		sh [[/usr/bin/plutil -p "$HOME/Library/Preferences/com.apple.dock.plist" >"$TMPDIR/dock" || exit 1
			grep -qF '"autohide" => false' "$TMPDIR/dock"]],

		-- 15 · 10.9 · a formula, a cask, and a cask only the host file
		--      names
		sh [[test -d "$HOMEBREW_PREFIX/Cellar/neovim" || exit 1
			test -d "$HOMEBREW_PREFIX/Caskroom/ghostty" || exit 1
			test -d "$HOMEBREW_PREFIX/Caskroom/steam"]],

		-- 16 · 10.10 · a declared agent and a brew service
		sh [[test -f "$HOME/Library/LaunchAgents/dev.stefan.notes-sync.plist" || exit 1
			test -f "$HOME/Library/LaunchAgents/homebrew.mxcl.redis.plist"]],

		-- 17 · 10.11 · one file per file of the directory source
		sh [[cmp -s "$HOME/.local/bin/notes-sync" "$HOME/.config/niwa/files/bin/notes-sync" || exit 1
			cmp -s "$HOME/.local/bin/repo-backup" "$HOME/.config/niwa/files/bin/repo-backup"]],

		-- 18 · 10.12 · the pinned binary landed executable, and it runs
		sh [[test -x "$HOME/.local/bin/lazygit" || exit 1
			"$HOME/.local/bin/lazygit" | grep -qx 'the release binary of the drill world']],

		-- 19 · 10.13
		expect.file("~/.from-niwa-rust"):contains("shared module"),

		-- 20, 21 · 10.13b · the custom kind's apply ran through its own
		--          handler, once, in the apply at step 8, and left the
		--          component installed
		expect.calls("rustup component add rust-analyzer"):count(1),
		expect.file("~/.rustup/drill/rust-analyzer"):exists(),

		-- 22 · 10.14 · the plugin sync ran in the apply at step 8
		expect.calls("nvim --headless"):count(1),

		-- 23 · 10.15 · the once body ran in the apply at step 8
		expect.calls("ssh-keygen -t ed25519"):count(1),

		-- 24 · 10.16 · the fixture ships a stamp, so its existence says
		--      nothing. This run rewrote it: it names airborne, the id
		--      niwa keeps for this machine, and the commit the config
		--      stands at.
		sh [[stamp="$HOME/.config/niwa/state/airborne.toml"
			grep -qx 'name = "airborne"' "$stamp" || exit 1
			id=$(cat "$HOME/.local/state/niwa/machine-id") || exit 1
			test -n "$id" || exit 1
			grep -qx "machine_id = \"$id\"" "$stamp" || exit 1
			head=$(git -C "$HOME/.config/niwa" rev-parse --short HEAD) || exit 1
			grep -qx "config = \"$head\"" "$stamp"]],

		-- 25 · 10.17
		run "niwa apply --yes --no-privileged --verify",

		-- 26 · 10.18 · no call after step 8, so not in the apply at
		--      step 25
		expect.calls("nvim --headless"):unchanged_since(step(8)),

		-- 27 · 10.19
		expect.calls("ssh-keygen"):unchanged_since(step(8)),

		-- 28, 29, 30 · 10.20
		expect.calls("brew install"):unchanged_since(step(8)),
		expect.calls("npm install"):unchanged_since(step(8)),
		expect.calls("mise use"):unchanged_since(step(8)),

		-- 31 · 10.21 · the check at step 25 answered in sync
		expect.calls("rustup component add"):unchanged_since(step(8)),

		-- 32 · the apply L1 pairs with step 25
		run "niwa apply --yes --no-privileged --verify",
	},
}
