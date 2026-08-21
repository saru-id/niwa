--!strict
-- The interior shapes: what the drills reach from inside a command
-- niwa was told to run.
--
-- `src/exec.rs` spawns `/bin/sh` by absolute path, so the shell never
-- reaches a shim, but every bare name inside the command resolves on
-- PATH. On a scenario machine that resolution walks past the shims,
-- because a machine plants one shim per inventoried tool and none of
-- these is inventoried. A harvest shims every executable on the
-- drill's own PATH instead, so it sees them all, and this file is
-- where each is written down.
--
-- These are not tools niwa spawns. Every one of those has a contract
-- entry and a cite. These are tools a config asked for, and the
-- config that asked is named on each line. A shape here that no drill
-- produces any more is a red gate: the list shrinks as drills retire.
--
-- `drills harvest --check` reads this file and refuses any shape that
-- is neither inventoried nor here.
return exempt {
	{
		tool = "cat",
		argv = { "{path}" },
		drill = "13-custom-kinds",
		line = 'read.exec("cat $HOME/register 2>/dev/null")',
	},
	{
		tool = "mkdir",
		argv = { "-p", "{path}" },
		drill = "13-custom-kinds",
		line = "act.exec(`mkdir -p $HOME/markers && touch $HOME/markers/{spec.name}`)",
	},
	{
		tool = "touch",
		argv = { "{path}" },
		drill = "13-custom-kinds",
		line = "act.exec(`touch $HOME/rooted-{spec.name}`)",
	},
	{
		tool = "nvim",
		argv = { "--headless", "+Lazy! sync", "+qa" },
		drill = "10-example-acceptance",
		line = 'niwa.run("nvim --headless \'+Lazy! sync\' +qa", { timeout = "5m" })',
	},
	{
		tool = "rustup",
		argv = { "component", "list", "--installed" },
		drill = "10-example-acceptance",
		line = 'read.exec("rustup component list --installed")',
	},
	{
		tool = "rustup",
		argv = { "component", "add", "rust-analyzer" },
		drill = "10-example-acceptance",
		line = "act.exec(`rustup component add {spec.name}`)",
	},
	{
		tool = "ssh-keygen",
		argv = { "-t", "ed25519", "-N", "", "-f", "{path}" },
		drill = "10-example-acceptance",
		line = 'niwa.run(`ssh-keygen -t ed25519 -N "" -f {niwa.home}/.ssh/id_ed25519`)',
	},
}
