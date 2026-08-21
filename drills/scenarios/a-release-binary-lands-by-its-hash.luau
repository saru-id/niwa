--!strict
-- A release is installed by checksum, never by trust. `update` asks
-- the repository what it serves, downloads the asset once to hash it,
-- and writes the version and the digest into the lock. `apply`
-- downloads again, holds the bytes to the digest the lock pins, and
-- puts the binary where a person's PATH will find it, executable.
--
-- The last two steps are the point: a lock that names a digest those
-- bytes do not have is refused, and nothing lands. The world serves
-- one constant asset, so what moves here is the pin and never the
-- bytes.
return scenario {
	name = "a-release-binary-lands-by-its-hash",
	cites = { "C05-11" },
	base = "lived-in",
	only = "stub",

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.github_release { repo = "drills/fd", bin = "fd" }
		]],

		-- 2 · the pin is resolved before anything is installed
		run "niwa update",

		-- 3, 4 · and the lock carries the version upstream serves and
		--        the digest of the bytes it served. That digest is a
		--        constant, so a lock naming any other one is a resolve
		--        that hashed something else
		expect.file("~/.config/niwa/niwa.lock"):contains("9.9.9"),
		expect.file("~/.config/niwa/niwa.lock"):contains(
			"6cf275eb3d7256529f5ff408440294569e4e5867f29da02d8baf17e69a5e9c32"),

		-- 5
		run "niwa apply --yes",

		-- 6, 7 · the binary landed where a PATH finds it, executable
		expect.file("~/.local/bin/fd"):exists(),
		expect.file("~/.local/bin/fd"):mode("755"),

		-- 8 · and it holds the bytes the repository served, not a
		--     name the lock happened to agree with
		expect.file("~/.local/bin/fd"):contains("the release binary of the drill world"),

		-- 9 · the machine reads converged
		run "niwa plan",

		-- 10, 11 · a pin naming a digest those bytes do not have is
		--          refused, and the binary the apply would have
		--          written is not written
		sh [[rm -f $HOME/.local/bin/fd &&
			rm -rf $HOME/.local/state/niwa/cache &&
			/usr/bin/perl -0pi -e 's/(sha256 = ")[0-9a-f]+/${1}0000000000000000000000000000000000000000000000000000000000000000/s' \
				$HOME/.config/niwa/niwa.lock]],
		run "niwa apply --yes" { exit = 1, contains = { "sha256" } },

		-- 12 · nothing was installed on a digest that did not match
		expect.file("~/.local/bin/fd"):absent(),

		-- 13, 14, 15 · and a fresh resolve heals the pin
		run "niwa update",
		run "niwa apply --yes",
		expect.file("~/.local/bin/fd"):exists(),
	},
}
