--!strict
-- Every invocation niwa makes of brew. An argv shape that is not
-- here fails the scenario that produced it.
--
-- A real install lays a receipt under the Cellar, and niwa reads that
-- receipt rather than brew's exit code. These entries answer and
-- change nothing, so a scenario that needs a receipt belongs in the
-- shell tier.
return contract {
	tool = "brew",

	entries = {
		entry {
			name = "install-formulae",
			cite = "src/brew.rs:install",
			argv = { "install", "{formulae...}" },
			types = { formulae = "name" },
			respond = { exit = 0 },
		},

		-- The cask flag is what tells this from the entry above, so
		-- the formula names are held to a kind that refuses a word
		-- starting with a dash.
		entry {
			name = "install-casks",
			cite = "src/brew.rs:install",
			argv = { "install", "--cask", "{casks...}" },
			types = { casks = "name" },
			respond = { exit = 0 },
		},

		entry {
			name = "uninstall-formula",
			cite = "src/brew.rs:uninstall",
			argv = { "uninstall", "{formula}" },
			types = { formula = "name" },
			respond = { exit = 0 },
		},

		entry {
			name = "uninstall-cask",
			cite = "src/brew.rs:uninstall",
			argv = { "uninstall", "--cask", "{cask}" },
			types = { cask = "name" },
			respond = { exit = 0 },
		},

		-- Everything the config declares exists upstream. The drill
		-- world has no network, so this is a fixture, not an answer
		-- from Homebrew.
		entry {
			name = "info-formulae",
			cite = "src/brew.rs:exists_upstream",
			argv = { "info", "--formula", "{names...}" },
			types = { names = "name" },
			respond = { exit = 0 },
		},

		-- The same question about casks. niwa asks it once per kind,
		-- and the flag is the only thing that differs.
		entry {
			name = "info-casks",
			cite = "src/brew.rs:exists_upstream",
			argv = { "info", "--cask", "{names...}" },
			types = { names = "name" },
			respond = { exit = 0 },
		},

		-- Nothing is outdated: an empty list is what a converged
		-- machine reads, and the digest counts the lines.
		entry {
			name = "outdated-quiet",
			cite = "src/upstream.rs:outdated_counts",
			argv = { "outdated", "--quiet" },
			respond = { exit = 0, stdout = "" },
		},

		entry {
			name = "services-start",
			cite = "src/services.rs:brew_service_start",
			argv = { "services", "start", "{formula}" },
			types = { formula = "name" },
			respond = { exit = 0 },
		},

		entry {
			name = "services-stop",
			cite = "src/services.rs:brew_service_stop",
			argv = { "services", "stop", "{formula}" },
			types = { formula = "name" },
			respond = { exit = 0 },
		},
	},
}
