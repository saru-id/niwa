--!strict
-- The installer as the site prints it, `curl -fsSL niwa.rs | sh -s --
-- --config github:you/dotfiles`, on a machine without the Command Line
-- Tools. No base is named, so the release comes from the documented
-- address, named for the architecture `uname -m` answers. The uname
-- contract answers arm64 on every machine.
--
-- The tools are missing until the installer asks macOS for them. It
-- says so and triggers the install before it fetches anything, then
-- asks again until the tools answer. Here the install finishes the
-- moment it is asked for, so the second question is answered and
-- nothing sleeps. The marker that says the tools are missing stands in
-- the home, for state a real Mac keeps outside it.
--
-- The install step names the version, so the addresses can spell it.
-- What a person gets is the installer's default, which moves with
-- every release. The site's own test holds that default to the
-- crate's version on every pull request and every push to main, and
-- the release workflow holds it again at the tag. So the default is
-- the version the binary under test reports, and this scenario holds
-- the two to one number whenever the stub drills run. A hand step
-- runs the installer with no version and holds both the release it
-- announces and the address it fetched to that report. The address is read in the ledger file itself, on
-- the line the hand marked, because `expect.calls` drops a hand step's
-- calls. The step leaves its session first, as the install step does,
-- and kills that session whole after eight seconds: the runner's kill
-- at the hand step's ten second deadline reaches nothing that left its
-- session.
--
-- The repository the config names is upstream in the remotes
-- directory, where `github:` reaches it through the forwarded git.
return scenario {
	name = "the-installer-fetches-the-documented-release",
	cites = { "C01-04", "C13-03", "C13-04", "C13-13" },
	base = "lived-in",
	only = "stub",

	retires = {
		"12.2b",
		"12.3",
	},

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

		-- 4, 5, 6 · 12.2b · the install was triggered, then asked
		--           about again, and the tools are there now
		expect.calls("xcode-select --install"):count(1),
		expect.calls("xcode-select -p"):count(2),
		expect.file("~/.drill-no-clt"):absent(),

		-- 7 · triggered before anything was fetched
		expect.calls("xcode-select --install"):before("curl"),

		-- 8, 9 · 12.3 · the archive and its checksum, from the
		--        documented address, for this architecture
		expect.calls(
			"curl -fsSL --max-time 300 https://niwa.rs/release/niwa-0.1.2-macos-arm64.tar.gz"
		):count(1),
		expect.calls(
			"curl -fsSL --max-time 60 https://niwa.rs/release/niwa-0.1.2-macos-arm64.tar.gz.sha256"
		):count(1),

		-- 10 · the shorthand reached git as the https address, with
		--      the .git on the end
		expect.calls("git clone -q https://github.com/drills/dotfiles.git"):count(1),

		-- 11 · and the config it was given
		expect.file("~/.config/niwa/init.luau"):contains("from the fleet"),

		-- 12 · 12.3 · with no version named, the installer fetches the
		--      release the binary under test reports, from the
		--      documented address. It runs with no controlling terminal
		--      and with the config in place, so it prints the steps that
		--      come next and runs nothing.
		sh [[unset NIWA_VERSION NIWA_RELEASE_BASE
			version="$(niwa --version)" || exit 1
			version="${version#niwa }"
			/usr/bin/perl -e 'use POSIX; POSIX::setsid() > 0 or exit 125; $SIG{ALRM} = sub { kill "KILL", 0 }; alarm 8; system @ARGV; exit($? & 127 ? 128 + ($? & 127) : $? >> 8)' \
				/bin/sh payload/install.sh </dev/null >"$TMPDIR/default" 2>"$TMPDIR/default-err" || exit 1
			grep -qxF "fetching niwa-$version-macos-$(uname -m).tar.gz" "$TMPDIR/default" || exit 1
			grep -qxF "niwa $version is at ~/.local/bin/niwa" "$TMPDIR/default" || exit 1
			grep -F "\"https://niwa.rs/release/niwa-$version-macos-$(uname -m).tar.gz\"" "$NIWA_DRILL_DIR/calls.log" |
				grep -qF '"hand":true']],
	},
}
