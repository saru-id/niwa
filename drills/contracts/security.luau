--!strict
-- Every invocation niwa makes of security. An argv shape that is not
-- here fails the scenario that produced it.
--
-- The real keychain never hears from a drill. This one holds the
-- accounts the fixture names and nothing else, and it answers 44 for
-- the rest, which is the code security gives for an item it did not
-- find.
return contract {
	tool = "security",

	fixtures = {
		-- The secrets this machine's keychain holds.
		held = { "deploy-token" },
	},

	refusals = {
		-- What security says when the machine will not let this run
		-- ask the keychain at all. niwa reads only the exit code, so
		-- a denial and an absence are one answer to it.
		denied = {
			exit = 51,
			stderr = "security: SecKeychainSearchCopyNext: User interaction is not allowed.\n",
		},
	},

	entries = {
		entry {
			name = "keychain-has",
			cite = "src/secrets.rs:keychain_has",
			argv = { "find-generic-password", "-s", "niwa", "-a", "{account}" },
			respond = {
				{ when = fixture_holds("held", "{account}"), exit = 0 },
				{
					when = otherwise,
					exit = 44,
					stderr = "security: SecKeychainSearchCopyNext: The specified item could not be found in the keychain.\n",
				},
			},
		},

		-- The value itself, asked for only when a run applies a
		-- secret. No scenario does, so this entry always refuses, and
		-- only the entry above reads the `held` fixture.
		--
		-- A scenario that starts applying secrets finds that out
		-- loudly. The keychain answers nothing, the age file is not
		-- there either, and the plan fails naming both places it
		-- looked.
		entry {
			name = "keychain-read",
			cite = "src/secrets.rs:keychain_read",
			argv = { "find-generic-password", "-s", "niwa", "-a", "{account}", "-w" },
			respond = { exit = 44, stderr = "security: SecKeychainSearchCopyNext: The specified item could not be found in the keychain.\n" },
		},
	},
}
