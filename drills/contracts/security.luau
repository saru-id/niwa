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
		held = { "deploy-token", "kc-token" },
		-- What every one of them is worth. Which account was asked
		-- for is the question these scenarios ask; what the keychain
		-- stores under it is not, so one word answers for all of them.
		value = "from-the-keychain",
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
		-- Without `-w`, security prints the item's attributes rather
		-- than its value. niwa reads only the exit code, so one line
		-- of that dump stands for the whole of it; an answer that
		-- printed nothing would be a shape no keychain has.
		entry {
			name = "keychain-has",
			cite = "src/secrets.rs:keychain_has",
			argv = { "find-generic-password", "-s", "niwa", "-a", "{account}" },
			respond = {
				{
					when = fixture_holds("held", "{account}"),
					exit = 0,
					stdout = '    "acct"<blob>="{account}"\n',
				},
				{
					when = otherwise,
					exit = 44,
					stderr = "security: SecKeychainSearchCopyNext: The specified item could not be found in the keychain.\n",
				},
			},
		},

		-- The value itself, asked for when a run applies a secret.
		-- One account list answers both questions, so a keychain that
		-- says it holds a secret hands the same secret over.
		entry {
			name = "keychain-read",
			cite = "src/secrets.rs:keychain_read",
			argv = { "find-generic-password", "-s", "niwa", "-a", "{account}", "-w" },
			respond = {
				{ when = fixture_holds("held", "{account}"), exit = 0, stdout = "{value}\n" },
				{
					when = otherwise,
					exit = 44,
					stderr = "security: SecKeychainSearchCopyNext: The specified item could not be found in the keychain.\n",
				},
			},
		},
	},
}
