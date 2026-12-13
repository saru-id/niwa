--!strict
-- The invocations of rustup that the example config's custom kind
-- makes in its check and its apply, through `exec`. niwa never spawns
-- rustup itself. The kind's reverse runs `rustup component remove`,
-- and no entry holds it: no scenario undoes the example, and an undo
-- that reached it would be refused by the shim.
--
-- The kind is stateful the way the real tool is: the check reads the
-- installed list, and the apply moves it. An add lays a file under
-- `~/.rustup`, where the real rustup keeps its own state, and the list
-- answers by whether that file stands. So the list says what an
-- earlier add did, and the machine holds the state rather than the
-- shim. The laws read the file like any other: the first apply lays
-- it, and a second apply whose check answers in sync leaves it.
return contract {
	tool = "rustup",
	interior = true,

	fixtures = {
		-- The one component the example config asks for. The list has
		-- no word in its argv to name a component by, so the answer
		-- names this one.
		component = "rust-analyzer",
	},

	entries = {
		entry {
			name = "component-list",
			cite = "tests/fixtures/example/modules/dev.luau:43",
			argv = { "component", "list", "--installed" },
			respond = {
				{
					when = laid("{home}/.rustup/drill/{component}"),
					exit = 0,
					stdout = "{component}-aarch64-apple-darwin\n",
				},
				{ when = otherwise, exit = 0 },
			},
		},

		entry {
			name = "component-add",
			cite = "tests/fixtures/example/modules/dev.luau:47",
			argv = { "component", "add", "{name}" },
			respond = { exit = 0, effect = { fs.write("{home}/.rustup/drill/{name}", "") } },
		},
	},
}
