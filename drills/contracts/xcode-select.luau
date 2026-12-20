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
		-- The tools are there, unless a hand step laid the marker that
		-- says they are not. The marker stands in for the tools' own
		-- directory, which a real Mac keeps outside the home, under
		-- /Library/Developer. A stub machine has no stand-in for that
		-- directory, so a hand step lays the marker in the home. The
		-- installer asks again after it triggers the install, and the
		-- same marker answers it.
		entry {
			name = "tools-path",
			cite = "install.sh:36",
			argv = { "-p" },
			respond = {
				{ when = laid("{home}/.drill-no-clt"), exit = 2 },
				{
					when = otherwise,
					exit = 0,
					stdout = "/Library/Developer/CommandLineTools\n",
				},
			},
		},

		-- The install a person finishes at a dialog. Here it finishes
		-- at once: the marker goes, so the next -p answers and the
		-- installer's wait never sleeps.
		entry {
			name = "tools-install",
			cite = "install.sh:38",
			argv = { "--install" },
			respond = { exit = 0, effect = { fs.remove("{home}/.drill-no-clt") } },
		},
	},
}
