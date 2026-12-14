--!strict
-- Day one, from the installer this repository ships.
--
-- The installer runs on the machine with the machine's own tools in
-- front of it, so every call it makes of a tool the contracts name is
-- answered by a contract and written into the ledger like a call niwa
-- makes. That is the point of running it here rather than around it:
-- what the installer asks the world for is inventoried, and a call it
-- grows is a red gate the day it lands. The shell's own kit it moves
-- its work directory with, such as `mktemp`, `mkdir`, `chmod`, `mv`,
-- `grep` and `rm`, is the machine's own and is not in the ledger.
--
-- The first two installs are the line a person runs with nothing
-- after it: no version, no base, no config, on a machine without the
-- Command Line Tools. Running it twice is what proves the marker. The
-- second run replaces the binary, finds its own line in the profile,
-- and leaves it there. With no config the installer walks nothing, so
-- these two run on a terminal and still ask nothing.
--
-- The third names a mirror and a version. The stub curl answers every
-- address, so an exit 0 alone cannot tell the mirror from the default.
-- The ledger can: the archive and its checksum come from the mirror,
-- and no archive came from the default after the second install.
--
-- After the installs, the first 500 bytes of the installer run by hand
-- with a fresh home under the machine's temporary directory. No law
-- reads that directory.
--
-- The config arrives after the installs. The apply runs the binary
-- under test from the machine's bin. What the installs laid at
-- ~/.local/bin/niwa is the tar entry's own fixture, a recorder, and no
-- step here runs it.
return scenario {
	name = "the-installer-wires-the-path-once",
	cites = { "C01-04", "C13-03", "C13-13" },
	base = "lived-in",
	only = "stub",

	retires = {
		"12.1",
		"12.2",
		"12.4",
		"12.5",
		"12.6",
		"12.10",
		"12.11",
		"12.11e",
	},

	steps = {
		-- 1 · the Command Line Tools are not on this machine
		sh [[: >"$HOME/.drill-no-clt"]],

		-- 2 · 12.1 · the line a person runs, and it exits 0
		install {
			contains = { "next: open a new shell and run `niwa init`" },
		},

		-- 3 · 12.2 · the binary is there, with the mode that lets it run
		expect.file("~/.local/bin/niwa"):mode("755"),

		-- 4 · 12.4 · the marker is the guard, and it is in the profile
		expect.file("~/.zshrc"):contains("# added by niwa"),

		-- 5 · one archive
		expect.calls("curl -fsSL --max-time 300"):count(1),

		-- 6 · and the checksum beside it
		expect.calls("curl -fsSL --max-time 60"):count(1),

		-- 7 · nothing on the machine changes before the checksum
		expect.calls("curl -fsSL --max-time 300"):before("shasum -a 256"),

		-- 8
		expect.calls("tar -xzf"):count(1),

		-- 9 · 12.5 · the same line again, on the machine it left
		install {},

		-- 10 · it fetched and unpacked again
		expect.calls("tar -xzf"):count(2),

		-- 11 · 12.6 · and wired nothing a second time. The count is
		--      asked by hand because no assertion counts lines, and the
		--      marker standing twice is the failure this is here for.
		sh [[test "$(grep -c 'added by niwa' "$HOME/.zshrc")" -eq 1]],

		-- 12 · 12.10 · a mirror, named the way the drill named it. The
		--      version is named so the addresses below can spell it.
		install { version = "0.1.2", base = "mirror.test/niwa" },

		-- 13, 14, 15 · 12.11 · the mirror was asked, and the default
		--              was not
		expect.calls(
			"curl -fsSL --max-time 300 mirror.test/niwa/niwa-0.1.2-macos-arm64.tar.gz"
		):count(1),
		expect.calls(
			"curl -fsSL --max-time 60 mirror.test/niwa/niwa-0.1.2-macos-arm64.tar.gz.sha256"
		):count(1),
		expect.calls("curl -fsSL --max-time 300"):count(3),

		-- 16 · 12.11e · a cut-off stream installs nothing. The first 500
		--      bytes of the installer go to a shell with a fresh home,
		--      as the drill sent them, and the home stays without the
		--      binary and without a profile. The step runs under the
		--      machine's own PATH, shims first, so a tool a contract
		--      names would answer from a shim if the cut script called
		--      it. Byte 500 is one cut. The cargo test
		--      a_cut_off_installer_runs_only_its_named_boundary makes
		--      the rest that can run something: every line end, and
		--      every byte of each line outside the function body. It
		--      names the sixteen that run a command.
		sh [[mkdir "$TMPDIR/fresh-home" || exit 1
			head -c 500 payload/install.sh | HOME="$TMPDIR/fresh-home" /bin/sh >/dev/null 2>&1
			test ! -e "$TMPDIR/fresh-home/.local/bin/niwa" || exit 1
			test ! -e "$TMPDIR/fresh-home/.zshrc"]],

		-- 17
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.installed-here", { content = "day one" })
		]],

		-- 18
		run "niwa apply --yes",

		-- 19
		expect.file("~/.installed-here"):exists(),
	},
}
