--!strict
-- Every invocation niwa makes of brew. An argv shape that is not
-- here fails the scenario that produced it.
--
-- A real install lays a receipt under the Cellar, and niwa reads that
-- receipt rather than brew's exit code. So do these entries: an
-- install writes the receipt niwa will go looking for, and a formula
-- the machine has no bottle for writes nothing at all.
return contract {
	tool = "brew",

	fixtures = {
		-- Every package the drill machine installs arrives at this
		-- version. Nothing niwa reads cares which version it is, only
		-- that a receipt names one.
		version = "1.0.0",
		-- Formulae this machine cannot build. One invocation covering
		-- both a bottled and an unbottled name is what a partial
		-- install is.
		unbottled = { "broken" },
	},

	refusals = {
		-- Homebrew's own words when another brew already holds the
		-- lock on the prefix.
		locked = {
			exit = 1,
			stderr = "Error: Another active Homebrew process is already in progress.\nPlease wait for it to finish or terminate it to continue.\n",
		},
		-- A brew that says it worked and leaves nothing behind. The
		-- receipt is what niwa believes, so this exits zero.
		--
		-- One wound covers every formula the invocation named, and
		-- the refusal answers before the shim reads any of them. So
		-- these words name no package. A name here would be the
		-- wrong one the moment a scenario wounds another install.
		garbage = {
			exit = 0,
			stderr = "==> Downloading the bottle\n==> Pouring the bottle\nWarning: the post-install step did not finish\n",
		},
	},

	entries = {
		-- One invocation, one outcome per formula, one exit code for
		-- all of them: the shape a batched install takes.
		entry {
			name = "install-formulae",
			cite = "src/brew.rs:install",
			argv = { "install", "{formulae...}" },
			types = { formulae = "name" },
			each = "formulae",
			item = {
				{
					when = fixture_holds("unbottled", "{item}"),
					failed = true,
					stderr = "Error: {item}: no bottle available for this platform\n",
				},
				{
					when = otherwise,
					effect = {
						fs.write(
							"{brew_prefix}/Cellar/{item}/{version}/INSTALL_RECEIPT.json",
							[[{"installed_on_request":true}]]
						),
					},
				},
			},
			exit = { ok = 0, any_failed = 1 },
		},

		-- The cask flag is what tells this from the entry above, so
		-- the cask names are held to a kind that refuses a word
		-- starting with a dash. A cask leaves a directory, never a
		-- receipt file.
		entry {
			name = "install-casks",
			cite = "src/brew.rs:install",
			argv = { "install", "--cask", "{casks...}" },
			types = { casks = "name" },
			each = "casks",
			item = {
				{
					when = otherwise,
					effect = {
						fs.write("{brew_prefix}/Caskroom/{item}/{version}/.metadata", ""),
					},
				},
			},
			exit = { ok = 0, any_failed = 1 },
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
