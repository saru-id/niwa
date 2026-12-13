--!strict
-- The installer as the site prints it, `curl -fsSL niwa.rs | sh -s --
-- --config github:you/dotfiles`, on a machine without the Command Line
-- Tools. No base is named, so the release comes from the documented
-- address, named for this machine's architecture.
--
-- The tools are missing until the installer asks macOS for them. It
-- says so, triggers the install, and waits until `xcode-select -p`
-- answers, all before it fetches anything. Here the install finishes
-- the moment it is asked for, so the wait asks once more and never
-- sleeps. The marker that says the tools are missing stands in the
-- home, for state a real Mac keeps outside it.
--
-- The version is named rather than left to the installer's default.
-- The default moves with every release, and what this holds is the
-- address and the architecture.
--
-- The repository the config names is upstream in the remotes
-- directory, where `github:` reaches it through the forwarded git.
return scenario {
	name = "the-installer-fetches-the-documented-release",
	cites = { "C01-04", "C13-04" },
	base = "lived-in",
	only = "stub",

	steps = {
		-- 1 · the config repository, upstream
		sh [[git init -q -b main "$TMPDIR/dotfiles" || exit 1
			printf 'local niwa = require("@niwa")\nniwa.file("~/.cloned", { content = "from the fleet" })\n' \
				>"$TMPDIR/dotfiles/init.luau" || exit 1
			git -C "$TMPDIR/dotfiles" add -A || exit 1
			git -C "$TMPDIR/dotfiles" commit -qm dotfiles || exit 1
			mkdir -p "$NIWA_DRILL_REMOTES/drills" || exit 1
			git clone -q --bare "$TMPDIR/dotfiles" "$NIWA_DRILL_REMOTES/drills/dotfiles.git"]],

		-- 2 · the Command Line Tools are not on this machine
		sh [[: >"$HOME/.drill-no-clt"]],

		-- 3
		install {
			version = "0.1.2",
			args = { "--config", "github:drills/dotfiles" },
			tty = false,
			contains = {
				"the Command Line Tools are needed first; macOS will ask",
				"niwa 0.1.2 is at",
			},
		},

		-- 4, 5, 6 · the install was triggered, then waited for, and
		--           the tools are there now
		expect.calls("xcode-select --install"):count(1),
		expect.calls("xcode-select -p"):count(2),
		expect.file("~/.drill-no-clt"):absent(),

		-- 7 · before anything was fetched
		expect.calls("xcode-select --install"):before("curl"),

		-- 8, 9 · the archive and its checksum, from the documented
		--        address, for this architecture
		expect.calls(
			"curl -fsSL --max-time 300 https://niwa.rs/release/niwa-0.1.2-macos-arm64.tar.gz"
		):count(1),
		expect.calls(
			"curl -fsSL --max-time 60 https://niwa.rs/release/niwa-0.1.2-macos-arm64.tar.gz.sha256"
		):count(1),

		-- 10 · and the config it was given
		expect.file("~/.config/niwa/init.luau"):contains("from the fleet"),
	},
}
