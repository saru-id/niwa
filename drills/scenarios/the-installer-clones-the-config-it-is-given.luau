--!strict
-- The installer clones the config it is given, and with no terminal
-- it prints the steps that come next instead of walking them.
--
-- `--config` names a repository by its path, `~/seed`, which a hand
-- step lays. The installer clones it into ~/.config/niwa. It runs on
-- pipes in a session with no controlling terminal, the way `curl | sh`
-- runs in CI, so /dev/tty does not open and the walk stays printed:
-- the sealing key, the plan, the apply. The binary the release laid
-- records every call made of it and whether its stdin was a terminal,
-- on the screen and in $TMPDIR/walk. That file is not there after a
-- run with no terminal: nothing interactive ran.
--
-- The drill read stdout and stderr apart. An install step's screen is
-- stdout and then stderr, so every check the drill made of one stream
-- alone runs the installer by hand, on pipes, from the copy the
-- install steps ran. A hand step keeps the runner's terminal, so each
-- one leaves its session first, the way the install step does. A
-- detach that fails exits 125, which the installer never does. The
-- runner's kill at a hand step's ten second deadline reaches the
-- step's own process group and nothing that left its session, so each one
-- kills its whole session after eight seconds. The ledger drops what
-- those runs ask for, so a count reads the install steps alone. Their files live outside the home, where no law reads
-- them.
--
-- A config is one argument in one shape. A bare path is refused before
-- anything is fetched or changed. The `github:` shorthand expands to
-- the https address with `.git` on the end, which the forwarded git
-- reaches in the remotes directory. A ref after `@` is checked out
-- after the clone and is no part of the address.
return scenario {
	name = "the-installer-clones-the-config-it-is-given",
	cites = { "C10-12", "C13-13" },
	base = "lived-in",
	only = "stub",

	retires = {
		"12.11b",
		"12.11c",
		"12.11d",
		"12.11f",
		"12.11g",
		"12.11h",
		"12.20",
	},

	steps = {
		-- 1 · the config repository, at a path in the home
		sh [[git init -q -b main "$HOME/seed" || exit 1
			printf 'local niwa = require("@niwa")\nniwa.file("~/.cloned", { content = "from the fleet" })\n' \
				>"$HOME/seed/init.luau" || exit 1
			git -C "$HOME/seed" add -A || exit 1
			git -C "$HOME/seed" commit -qm seed]],

		-- 2 · 12.11b · the installer, told to clone it, and with no
		--     terminal
		install {
			version = "0.1.2",
			base = "https://drills.invalid/release",
			args = { "--config", "~/seed" },
			tty = false,
			contains = {
				"your config is at",
				"next, in a new shell:",
				"niwa seal-key restore",
				"niwa plan",
				"niwa apply",
			},
			lacks = { "stdin is" },
		},

		-- 3 · 12.11b · the clone is the repository's
		expect.file("~/.config/niwa/init.luau"):contains("from the fleet"),

		-- 4 · 12.11c, 12.20 · the same install from nothing, by hand: it
		--     exits 0, the steps that come next are on stdout, and the
		--     binary neither install laid ever ran
		sh [[rm -rf "$HOME/.config/niwa" || exit 1
			/usr/bin/perl -e 'use POSIX; POSIX::setsid() > 0 or exit 125; $SIG{ALRM} = sub { kill "KILL", 0 }; alarm 8; system @ARGV; exit($? & 127 ? 128 + ($? & 127) : $? >> 8)' \
				/bin/sh payload/install.sh --config "$HOME/seed" </dev/null >"$TMPDIR/printed" 2>"$TMPDIR/printed-err" || exit 1
			grep -qF 'next, in a new shell:' "$TMPDIR/printed" || exit 1
			grep -qF 'niwa seal-key restore' "$TMPDIR/printed" || exit 1
			grep -qF 'niwa plan' "$TMPDIR/printed" || exit 1
			grep -qF 'niwa apply' "$TMPDIR/printed" || exit 1
			! test -e "$TMPDIR/walk"]],

		-- 5 · 12.11d · again, over the config it cloned: it leaves it,
		--     and says so on stdout
		sh [[/usr/bin/perl -e 'use POSIX; POSIX::setsid() > 0 or exit 125; $SIG{ALRM} = sub { kill "KILL", 0 }; alarm 8; system @ARGV; exit($? & 127 ? 128 + ($? & 127) : $? >> 8)' \
				/bin/sh payload/install.sh --config "$HOME/seed" </dev/null >"$TMPDIR/again" 2>"$TMPDIR/again-err" || exit 1
			grep -qF 'a config already lives at ~/.config/niwa · leaving it' "$TMPDIR/again"]],

		-- 6 · 12.11f · a bare path is refused on stderr, naming
		--     --config, and no config is made
		sh [[rm -rf "$HOME/.config/niwa" || exit 1
			/usr/bin/perl -e 'use POSIX; POSIX::setsid() > 0 or exit 125; $SIG{ALRM} = sub { kill "KILL", 0 }; alarm 8; system @ARGV; exit($? & 127 ? 128 + ($? & 127) : $? >> 8)' \
				/bin/sh payload/install.sh "$HOME/seed" </dev/null >"$TMPDIR/bare" 2>"$TMPDIR/bare-err"
			test "$?" -eq 1 || exit 1
			grep -qF 'install: name the config repository with --config' "$TMPDIR/bare-err" || exit 1
			! test -e "$HOME/.config/niwa"]],

		-- 7 · 12.11g · the shorthand, for a repository upstream does not
		--     hold: the refusal on stderr names the address it expanded to
		sh [[/usr/bin/perl -e 'use POSIX; POSIX::setsid() > 0 or exit 125; $SIG{ALRM} = sub { kill "KILL", 0 }; alarm 8; system @ARGV; exit($? & 127 ? 128 + ($? & 127) : $? >> 8)' \
				/bin/sh payload/install.sh --config github:you/dotfiles </dev/null >"$TMPDIR/absent" 2>"$TMPDIR/absent-err"
			test "$?" -eq 1 || exit 1
			grep -q 'install: cannot clone https://github.com/you/dotfiles.git$' "$TMPDIR/absent-err"]],

		-- 8 · upstream now holds it: a tagged commit, and a later one
		--     on main
		sh [[repo="$TMPDIR/tagged"
			git init -q -b main "$repo" || exit 1
			printf 'local niwa = require("@niwa")\nniwa.file("~/.t", { content = "the tagged commit" })\n' \
				>"$repo/init.luau" || exit 1
			git -C "$repo" add -A || exit 1
			git -C "$repo" commit -qm tagged || exit 1
			git -C "$repo" tag v1 || exit 1
			printf 'local niwa = require("@niwa")\nniwa.file("~/.t", { content = "the main branch" })\n' \
				>"$repo/init.luau" || exit 1
			git -C "$repo" commit -qam later || exit 1
			mkdir -p "$NIWA_DRILL_REMOTES/you" || exit 1
			git clone -q --bare "$repo" "$NIWA_DRILL_REMOTES/you/dotfiles.git" || exit 1
			rm -rf "$HOME/.config/niwa"]],

		-- 9 · 12.11h · the shorthand with a ref
		install {
			version = "0.1.2",
			base = "https://drills.invalid/release",
			args = { "--config", "github:you/dotfiles@v1" },
			tty = false,
		},

		-- 10, 11, 12 · 12.11h · the ref is checked out, and the address it
		--              cloned did not carry it
		expect.file("~/.config/niwa/init.luau"):contains("the tagged commit"),
		expect.file("~/.config/niwa/init.luau"):lacks("the main branch"),
		expect.calls("git clone -q https://github.com/you/dotfiles.git"):count(1),
	},
}
