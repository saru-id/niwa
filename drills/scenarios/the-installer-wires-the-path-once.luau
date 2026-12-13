--!strict
-- Day one, from the installer this repository ships.
--
-- The installer runs on the machine with the machine's own tools in
-- front of it, so every call it makes is answered by a contract and
-- written into the ledger like a call niwa makes. That is the point of
-- running it here rather than around it: what the installer asks the
-- world for is inventoried, and a call it grows is a red gate the day
-- it lands.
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
-- The config arrives after the installs, and the binary they laid
-- applies it. That binary is what the release archive held, which
-- here is the tar entry's own fixture, so the apply is the binary
-- under test.
return scenario {
	name = "the-installer-wires-the-path-once",
	cites = { "C01-04", "C13-01", "C13-03", "C13-13" },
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
	},

	-- A cut-off installer is no install step: the shell reads a stream
	-- that stops, and no option of the step cuts one.
	residue = {
		{
			check = "12.11e",
			rows = { "C01-04", "C13-03" },
			why = "test:a_cut_off_installer_runs_nothing feeds /bin/sh the installer cut at byte 500, the drill's cut, and at every line end before the last, with an empty PATH and an empty home, and holds that no cut exits 127 and that the home stays empty at its top level; a cut right after the four bytes `main` on the last line is a whole command and runs the installer with no arguments, and a builtin that a cut inside a line reaches exits with no 127",
		},
	},

	steps = {
		-- 1 · the Command Line Tools are not on this machine
		sh [[: >"$HOME/.drill-no-clt"]],

		-- 2 · 12.1 · the line a person runs, and it exits 0
		install {
			contains = { "next: open a new shell and run `niwa init`" },
		},

		-- 3 · 12.2 · the binary is there, and it runs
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

		-- 16
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.installed-here", { content = "day one" })
		]],

		-- 17
		run "niwa apply --yes",

		-- 18
		expect.file("~/.installed-here"):exists(),
	},
}
