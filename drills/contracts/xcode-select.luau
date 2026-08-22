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

		-- Nothing reaches this: xcode-select -p answers on every image
		-- a drill runs, so the installer never takes the --install
		-- branch. It is here because install.sh's conditional has two
		-- halves, and the inventory documents the call the else half
		-- would make.
		entry {
			name = "tools-install",
			cite = "install.sh:38",
			argv = { "--install" },
			respond = { exit = 0 },
		},
	},
}
