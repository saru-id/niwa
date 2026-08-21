--!strict
-- Every invocation the installer makes of xcode-select. An argv shape
-- that is not here fails the scenario that produced it.
--
-- niwa itself never asks for the Command Line Tools. The installer
-- does, because the config repository needs git and git comes with
-- them, and the installer's calls are held to a contract like niwa's.
return contract {
	tool = "xcode-select",

	entries = {
		-- The tools are already there on every drill machine, which
		-- is what keeps the trigger-and-wait below out of the stub
		-- world: waiting is a person at a dialog, and no scenario has
		-- one.
		entry {
			name = "tools-path",
			cite = "install.sh:36",
			argv = { "-p" },
			respond = { exit = 0, stdout = "/Library/Developer/CommandLineTools\n" },
		},

		-- Nothing in the stub world reaches this, because the path
		-- above answers. It is here because the call is real, and a
		-- real-world scenario on the factory-new image makes it.
		entry {
			name = "tools-install",
			cite = "install.sh:38",
			argv = { "--install" },
			respond = { exit = 0 },
		},
	},
}
