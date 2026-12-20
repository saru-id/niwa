--!strict
-- On a terminal the installer does not stop at the printed steps. With
-- a config in place and /dev/tty open, it runs the binary it laid: the
-- sealing key first when the config carries one in escrow, then the
-- attended apply, each with its stdin on the terminal.
--
-- The binary the release laid is the tar entry's recorder, not niwa.
-- It writes how it was called to the screen and to the end of
-- $TMPDIR/walk, and asks nothing. So this holds what the installer
-- runs, in what order, and where its stdin is. What niwa does when it
-- runs there is held where niwa runs: the apply's checklist by the
-- cargo tests, and the one passphrase by the-escrow-crosses-machines.
--
-- Two configs, cloned from paths in the home. The seed seals nothing.
-- The sealed one carries `secrets/seal-key.age`, which is the whole of
-- what the installer reads to decide; its bytes are a stand-in, and
-- nothing here decrypts them. The seed walks last, so the config the
-- laws read at the end is one with no escrow to restore.
return scenario {
	name = "on-a-terminal-the-installer-walks",
	cites = { "C10-12" },
	base = "lived-in",
	only = "stub",

	retires = {
		"12.15",
		"12.16",
		"12.17",
		"12.18",
		"12.19",
	},

	steps = {
		-- 1 · two config repositories, one with a key in escrow
		sh [[git init -q -b main "$HOME/seed" || exit 1
			printf 'local niwa = require("@niwa")\nniwa.file("~/.cloned", { content = "from the fleet" })\n' \
				>"$HOME/seed/init.luau" || exit 1
			git -C "$HOME/seed" add -A || exit 1
			git -C "$HOME/seed" commit -qm seed || exit 1
			git init -q -b main "$HOME/sealed" || exit 1
			cp "$HOME/seed/init.luau" "$HOME/sealed/init.luau" || exit 1
			mkdir "$HOME/sealed/secrets" || exit 1
			printf 'age-encryption.org/v1\n' >"$HOME/sealed/secrets/seal-key.age" || exit 1
			git -C "$HOME/sealed" add -A || exit 1
			git -C "$HOME/sealed" commit -qm sealed]],

		-- 2 · 12.18, 12.19 · the sealed config, on a terminal: the key is
		--     restored first and the apply follows it
		install {
			version = "0.1.2",
			base = "https://drills.invalid/release",
			args = { "--config", "~/sealed" },
			tty = {
				expect "niwa seal-key restore · stdin is a tty",
				expect "niwa apply · stdin is a tty",
			},
		},

		-- 3 · 12.18, 12.19 · in that order, and nothing else ran
		sh [[test "$(sed -n 1p "$TMPDIR/walk")" = "niwa seal-key restore · stdin is a tty" || exit 1
			test "$(sed -n 2p "$TMPDIR/walk")" = "niwa apply · stdin is a tty" || exit 1
			test "$(wc -l <"$TMPDIR/walk")" -eq 2]],

		-- 4 · a machine with neither the config nor the record
		sh [[rm -rf "$HOME/.config/niwa" "$TMPDIR/walk"]],

		-- 5 · 12.15, 12.16, 12.17 · the seed, on a terminal: the walk
		--     applies and stands in for the printed steps
		install {
			version = "0.1.2",
			base = "https://drills.invalid/release",
			args = { "--config", "~/seed" },
			tty = { expect "niwa apply · stdin is a tty" },
			lacks = { "next, in a new shell" },
		},

		-- 6 · 12.15, 12.16 · the apply was the first call, and no key
		--     was restored
		sh [[test "$(sed -n 1p "$TMPDIR/walk")" = "niwa apply · stdin is a tty" || exit 1
			! grep -qF 'seal-key' "$TMPDIR/walk"]],
	},
}
