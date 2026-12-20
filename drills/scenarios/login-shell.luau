--!strict
-- The login shell on a machine where changing it would be real.
--
-- `niwa.login_shell` is two privileged steps that travel together: a
-- line in /etc/shells and a chsh. Neither is written at this version,
-- and the declaration answers that it did not look rather than
-- pretending either happened.
--
-- The reading that needs a machine is the negative. /etc/shells is a
-- file the whole Mac shares and the account's shell is in the
-- directory service, so both are asked here as a person would ask
-- them: the file is compared against the copy taken before, and the
-- shell is read back out of the directory. Neither moved.
return scenario {
	name = "login-shell",
	cites = { "C05-15" },
	base = "lived-in",
	only = "real",

	steps = {
		-- 1 · the file and the account, as the machine came with them
		sh [[cp /etc/shells "$HOME/.shells-as-it-was" &&
			dscl . -read /Users/"$(id -un)" UserShell >"$HOME/.shell-as-it-was"]],

		-- 2 · a shell that is on the machine and is not the one the
		--     account uses, so a chsh that ran would show
		given.config [[
			local niwa = require("@niwa")
			niwa.login_shell("/bin/ksh")
		]],

		-- 3
		run "niwa plan" {
			contains = { "1 resource", "not yet checkable in this build" },
		},

		-- 4
		run "niwa apply --yes",

		-- 5 · the shared file is untouched
		sh [[cmp -s /etc/shells "$HOME/.shells-as-it-was"]],

		-- 6 · and the account still opens the shell it opened before
		sh [[dscl . -read /Users/"$(id -un)" UserShell |
			cmp -s - "$HOME/.shell-as-it-was"]],
	},
}
