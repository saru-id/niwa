--!strict
-- A tampered archive installs nothing. The installer holds the archive
-- to the checksum published beside it before it unpacks anything, and
-- a mismatch stops it with the machine as it was.
--
-- The first install lays the binary. The second asks for 6.6.6, whose
-- checksum list the shasum contract answers as a mismatch. It exits 1,
-- says nothing was installed, and never unpacks: the ledger keeps an
-- install step's calls, and it holds the one unpack of the first
-- install. The binary is the same file afterwards, by inode and by
-- digest. Every archive in this world holds the same bytes, so the
-- digest alone could not see an install that went ahead. The inode
-- can, because the installer moves a new file into place.
--
-- The shasum contract decides the mismatch by the checksum list's
-- name and never compares bytes. What this holds is the installer's
-- side: it asks for the comparison before it unpacks, and it stops on
-- the answer. A failed detach also exits 1, so the step reads the
-- refusal only the installer prints.
--
-- The installs run on pipes with no controlling terminal. A piped
-- install's screen is stdout and then stderr, so the refusal is read
-- once more by hand, on stderr alone. That second refusal runs from
-- the copy of the installer the install steps ran, after the count,
-- because the ledger drops a hand step's calls. Its files live outside
-- the home, where no law reads them.
return scenario {
	name = "a-tampered-archive-installs-nothing",
	cites = { "C01-04", "C13-03", "C13-13" },
	base = "lived-in",
	only = "stub",

	retires = {
		"12.7",
		"12.8",
		"12.9",
	},

	steps = {
		-- 1 · the doctor the laws run reads a config
		given.config [[
			local niwa = require("@niwa")
		]],

		-- 2
		install {
			version = "0.1.2",
			base = "https://drills.invalid/release",
			tty = false,
		},

		-- 3 · the binary as the first install laid it
		sh [[{ /usr/bin/stat -f '%i' "$HOME/.local/bin/niwa" &&
			/usr/bin/shasum -a 256 "$HOME/.local/bin/niwa"; } >"$TMPDIR/before"]],

		-- 4 · 12.7 · the tampered release is refused, and says so
		install {
			version = "6.6.6",
			base = "https://drills.invalid/release",
			tty = false,
			exit = 1,
			contains = { "install: the checksum does not match; nothing was installed" },
			lacks = { "niwa 6.6.6 is at" },
		},

		-- 5 · it never unpacked the archive
		expect.calls("tar -xzf"):count(1),

		-- 6 · 12.9 · the binary is the same file with the same bytes
		sh [[{ /usr/bin/stat -f '%i' "$HOME/.local/bin/niwa" &&
			/usr/bin/shasum -a 256 "$HOME/.local/bin/niwa"; } |
			/usr/bin/cmp -s - "$TMPDIR/before"]],

		-- 7 · 12.8 · the refusal is on stderr
		sh [[NIWA_VERSION=6.6.6 NIWA_RELEASE_BASE=https://drills.invalid/release \
			/bin/sh payload/install.sh >"$TMPDIR/refused" 2>"$TMPDIR/refused-err"
			test "$?" -eq 1 || exit 1
			grep -qF 'nothing was installed' "$TMPDIR/refused-err" || exit 1
			! grep -qF 'nothing was installed' "$TMPDIR/refused"]],
	},
}
