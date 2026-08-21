--!strict
-- Every invocation niwa makes of security. An argv shape that is not
-- here fails the scenario that produced it.
--
-- The real keychain never hears from a drill. Both entries answer 44,
-- which is the code security gives for an item it did not find, so a
-- secret is read from the config or not at all.
return contract {
	tool = "security",

	entries = {
		entry {
			name = "keychain-has",
			cite = "src/secrets.rs:keychain_has",
			argv = { "find-generic-password", "-s", "niwa", "-a", "{account}" },
			respond = { exit = 44, stderr = "security: SecKeychainSearchCopyNext: The specified item could not be found in the keychain.\n" },
		},

		entry {
			name = "keychain-read",
			cite = "src/secrets.rs:keychain_read",
			argv = { "find-generic-password", "-s", "niwa", "-a", "{account}", "-w" },
			respond = { exit = 44, stderr = "security: SecKeychainSearchCopyNext: The specified item could not be found in the keychain.\n" },
		},
	},
}
