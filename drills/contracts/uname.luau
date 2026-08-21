--!strict
-- Every invocation niwa and its installer make of uname. An argv
-- shape that is not here fails the scenario that produced it.
return contract {
	tool = "uname",

	fixtures = {
		-- The machine every drill runs on, whatever the computer
		-- underneath is. A release asset is named after the
		-- architecture, so a canned answer is what makes the URL the
		-- installer fetches the same on any developer's machine.
		arch = "arm64",
	},

	entries = {
		-- The fallback host name. niwa asks scutil first and comes
		-- here when scutil answers nothing, so both answer the same
		-- word: a stamp reads the same whichever one spoke.
		entry {
			name = "node-name",
			cite = "src/facts.rs:gather",
			argv = { "-n" },
			respond = { exit = 0, stdout = "drillhost\n" },
		},

		-- The installer names the release asset after the machine it
		-- is installing onto.
		entry {
			name = "machine-arch",
			cite = "install.sh:20",
			argv = { "-m" },
			respond = { exit = 0, stdout = "{arch}\n" },
		},

		-- niwa is a macOS tool, and this is the installer refusing to
		-- run anywhere else. It answers Darwin, so the refusal is the
		-- path no drill takes.
		entry {
			name = "machine-kernel",
			cite = "install.sh:32",
			argv = { "-s" },
			respond = { exit = 0, stdout = "Darwin\n" },
		},
	},
}
