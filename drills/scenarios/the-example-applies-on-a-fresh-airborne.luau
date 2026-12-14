--!strict
-- The example config is the acceptance suite. It is the repository a
-- person reads first: every feature of the API in one config. On a
-- fresh machine named airborne it checks clean, pins its versions and
-- applies everything that needs no administrator. A second apply
-- passes --verify and makes none of the calls the drill forbade: no
-- plugin sync, no key, no package install and no component add.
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
-- The stub machine's niwa reads three things on the host's own disk.
-- It reads /Library/Preferences/com.apple.alf.plist and
-- /Library/Preferences/com.apple.loginwindow.plist, and it asks
-- whether /Library/Apple/usr/share/rosetta stands. Nothing is spawned
-- for them and nothing is written. So the plan at step 12 depends on
-- the host, as the drill's did. A /Library domain is pending wherever
-- its plist does not already hold the module's value: the firewall's
-- is, on a disk with no firewall plist. The rosetta run is pending
-- only where rosetta is absent, and the plan read is never held to the
-- rosetta line. --no-privileged leaves all of them as they are, and
-- the run never reaches softwareupdate. On a host where both plists
-- already hold the module's values, no /Library line prints and step
-- 12 is red. The drill was red there too where rosetta stood, and
-- green where rosetta was absent.
--
-- The release asset this world serves is a bare binary. The unpack of
-- a tarball is held by the cargo test
-- `a_release_tarball_installs_the_binary_it_holds` in tests/output.rs.
--
-- The hand steps that read the first apply stand between the first
-- apply and the second, so L1 cannot pair those two. The ledger holds
-- the second apply, step 28, to the calls it may not make. L1 reads
-- what the third apply, step 35, changed against what step 28 left.
--
-- The module sets the Dock's autohide to true and the host file sets
-- it to false. Work stays pending after the first apply, so the second
-- and third applies run their execute pass, and that pass meets both
-- declarations. Neither apply writes the key or restarts the Dock.
-- The pending work is the /Library domain step 12 reads, which
-- --no-privileged leaves as it is. Each later apply reads its own
-- summary, which an apply with nothing to do never prints.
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

		-- 8, 9, 10 · no verb so far added the component, synced the
		--            plugins or ran the once body, so the counts at 23,
		--            25 and 26 are the first apply's alone
		expect.calls("rustup component add"):count(0),
		expect.calls("nvim --headless"):count(0),
		expect.calls("ssh-keygen"):count(0),

		-- 11 · 10.4
		run "niwa apply --yes --no-privileged",

		-- 12 · 10.4a, 10.4b, 10.4c · the plan on pipes, read on stdout
		--      alone. Pending work remains, a /Library domain is part of
		--      it, and nothing the apply could do is left.
		sh [[niwa plan >"$TMPDIR/pending" 2>"$TMPDIR/pending-err"
			test "$?" -eq 2 || exit 1
			grep -qF '/Library/Preferences/' "$TMPDIR/pending" || exit 1
			! grep -Eq 'zshrc|starship|ghostty|netrc|brew\.formula|brew\.cask|npm:|mise:|service:|lazygit|com\.apple\.dock|com\.apple\.finder|nvim' "$TMPDIR/pending"]],

		-- 13 · 10.5 · both shell files are the repository's bytes
		sh [[cmp -s "$HOME/.zshrc" "$HOME/.config/niwa/files/zshrc" || exit 1
			cmp -s "$HOME/.config/starship.toml" "$HOME/.config/niwa/files/starship.toml"]],

		-- 14 · 10.6 · a link, and into the repository
		sh [[test -L "$HOME/.config/nvim" || exit 1
			test "$(readlink "$HOME/.config/nvim")" = "$HOME/.config/niwa/files/nvim"]],

		-- 15, 16 · 10.7 · the token the keychain did not hold, from
		--          the sealed file, owner-only. The drill read the
		--          token from the keychain, and
		--          `the-keychain-outranks-the-sealed-file` holds that
		--          read.
		expect.file("~/.netrc"):contains("machine api.github.com login stefan password gh-token-value"),
		expect.file("~/.netrc"):mode("600"),

		-- 17 · 10.8 · the host file's autohide wins over the module's
		sh [[/usr/bin/plutil -p "$HOME/Library/Preferences/com.apple.dock.plist" >"$TMPDIR/dock" || exit 1
			grep -qF '"autohide" => false' "$TMPDIR/dock"]],

		-- 18 · 10.9 · a formula, a cask, and a cask only the host file
		--      names
		sh [[test -d "$HOMEBREW_PREFIX/Cellar/neovim" || exit 1
			test -d "$HOMEBREW_PREFIX/Caskroom/ghostty" || exit 1
			test -d "$HOMEBREW_PREFIX/Caskroom/steam"]],

		-- 19 · 10.10 · a declared agent and a brew service
		sh [[test -f "$HOME/Library/LaunchAgents/dev.stefan.notes-sync.plist" || exit 1
			test -f "$HOME/Library/LaunchAgents/homebrew.mxcl.redis.plist"]],

		-- 20 · 10.11 · one file per file of the directory source
		sh [[cmp -s "$HOME/.local/bin/notes-sync" "$HOME/.config/niwa/files/bin/notes-sync" || exit 1
			cmp -s "$HOME/.local/bin/repo-backup" "$HOME/.config/niwa/files/bin/repo-backup"]],

		-- 21 · 10.12 · the pinned binary landed executable, and it runs
		sh [[test -x "$HOME/.local/bin/lazygit" || exit 1
			"$HOME/.local/bin/lazygit" | grep -qx 'the release binary of the drill world']],

		-- 22 · 10.13
		expect.file("~/.from-niwa-rust"):contains("shared module"),

		-- 23, 24 · 10.13b · the custom kind's apply ran through its own
		--          handler, once, in the apply at step 11, and left the
		--          component installed
		expect.calls("rustup component add rust-analyzer"):count(1),
		expect.file("~/.rustup/drill/rust-analyzer"):exists(),

		-- 25 · 10.14 · the plugin sync ran in the apply at step 11
		expect.calls("nvim --headless"):count(1),

		-- 26 · 10.15 · the once body ran in the apply at step 11
		expect.calls("ssh-keygen -t ed25519"):count(1),

		-- 27 · 10.16 · the fixture ships a stamp, so its existence says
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

		-- 28 · 10.17 · the execute pass ran and changed nothing
		run "niwa apply --yes --no-privileged --verify" { contains = { "· 0 changed ·" } },

		-- 29 · 10.18 · no call after step 11, so not in the apply at
		--      step 28
		expect.calls("nvim --headless"):unchanged_since(step(11)),

		-- 30 · 10.19
		expect.calls("ssh-keygen"):unchanged_since(step(11)),

		-- 31, 32, 33 · 10.20
		expect.calls("brew install"):unchanged_since(step(11)),
		expect.calls("npm install"):unchanged_since(step(11)),
		expect.calls("mise use"):unchanged_since(step(11)),

		-- 34 · 10.21 · the check at step 28 answered in sync
		expect.calls("rustup component add"):unchanged_since(step(11)),

		-- 35 · the apply L1 pairs with step 28
		run "niwa apply --yes --no-privileged --verify" { contains = { "· 0 changed ·" } },

		-- 36, 37 · the host file's override was written in the apply
		--          at step 11 and in neither apply after it
		expect.calls("killall Dock"):unchanged_since(step(11)),
		expect.calls("killall cfprefsd"):unchanged_since(step(11)),
	},
}
