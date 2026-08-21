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
-- Running it twice is what proves the marker. The second run replaces
-- the binary, finds its own line in the profile, and leaves it there.
--
-- The config is in place before the installer starts, so the walk at
-- the end of the installer runs the binary it just laid down. That
-- binary is what the release archive held, which here is the tar
-- entry's own fixture.
return scenario {
	name = "the-installer-wires-the-path-once",
	cites = { "C13-03" },
	base = "lived-in",
	only = "stub",

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.installed-here", { content = "day one" })
		]],

		-- 2
		install {
			version = "0.1.2",
			base = "https://drills.invalid/release",
		},

		-- 3
		expect.file("~/.local/bin/niwa"):exists(),

		-- 4 · the marker is the guard, and it is in the profile once
		expect.file("~/.zshrc"):contains("# added by niwa"),

		-- 5 · one archive
		expect.calls("curl -fsSL --max-time 300"):count(1),

		-- 6 · and the checksum beside it
		expect.calls("curl -fsSL --max-time 60"):count(1),

		-- 7 · nothing on the machine changes before the checksum
		expect.calls("curl -fsSL --max-time 300"):before("shasum -a 256"),

		-- 8
		expect.calls("tar -xzf"):count(1),

		-- 9 · the same installer again, on the machine it left
		install {
			version = "0.1.2",
			base = "https://drills.invalid/release",
		},

		-- 10 · it fetched and unpacked again
		expect.calls("tar -xzf"):count(2),

		-- 11 · and wired nothing a second time. The count is asked by
		-- hand because no assertion counts lines, and the marker
		-- standing twice is the failure this is here for.
		sh [[test "$(grep -c 'added by niwa' "$HOME/.zshrc")" -eq 1]],

		-- 12
		run "niwa apply --yes",

		-- 13
		expect.file("~/.installed-here"):exists(),
	},
}
