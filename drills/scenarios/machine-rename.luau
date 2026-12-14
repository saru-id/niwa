--!strict
-- A Mac that was renamed, and the stamp that did not lose it.
--
-- The identity a stamp keys on is the hardware's, read out of the I/O
-- registry, and the name beside it is only what the machine is called
-- today. The stub world can only fake that: it writes a stamp under
-- another name and hands it the machine's own id. Here the machine is
-- really renamed, between two applies, and the id that carries across
-- is the one the platform gave this guest.
--
-- The rename is the runner's own hand with sudo, which is what the
-- image grants setup. Nothing niwa does here is elevated, and nothing
-- needs to be: niwa reads the name and never sets it.
--
-- The system tools are spelled out in full. sudo carries none of the
-- drill's environment, so a shim reached by its bare name under sudo
-- would find no machine to write its ledger to; and a tool the
-- scenario reaches for itself has nothing to do with the ledger
-- anyway.
return scenario {
	name = "machine-rename",
	cites = { "C10-06", "C10-10" },
	base = "lived-in",
	only = "real",

	steps = {
		-- 1 · a machine with a name of its own
		sh [[sudo -n /usr/sbin/scutil --set LocalHostName drill-before]],

		-- 2
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.named", { content = "declared\n" })
		]],

		-- 3
		run "niwa apply --yes",

		-- 4 · the stamp is filed under the name the machine had
		expect.file("~/.config/niwa/state/drill-before.toml"):exists(),

		-- 5 · and then somebody renames the Mac
		sh [[sudo -n /usr/sbin/scutil --set LocalHostName drill-after]],

		-- 6 · the next apply says so rather than quietly orphaning
		--     the file the old name owns
		run "niwa apply --yes" {
			contains = {
				[[this machine was "drill-before", now "drill-after": rename hosts/drill-before.luau and state/drill-before.toml to match]],
			},
		},

		-- 7 · a stamp under the new name stands beside the old one
		expect.file("~/.config/niwa/state/drill-after.toml"):exists(),

		-- 8 · and both are this machine, because the key is the
		--     hardware's identity and not the name
		sh [[own=$(/usr/sbin/ioreg -rd1 -c IOPlatformExpertDevice |
				awk -F'"' '/IOPlatformUUID/{print $4}')
			test -n "$own" &&
			grep -q "machine_id = \"$own\"" "$HOME/.config/niwa/state/drill-before.toml" &&
			grep -q "machine_id = \"$own\"" "$HOME/.config/niwa/state/drill-after.toml"]],
	},
}
