--!strict
-- Two npm globals and two mise tools. Each provider is asked once for
-- its whole list, and presence afterwards is what the provider left on
-- the machine: a package's own package.json under the global root,
-- and mise's install directory for the tool. The machine is converged
-- straight after, and undo unwinds through both providers.
--
-- The scoped package is the point of check 4: `@biomejs/biome` nests a
-- directory inside a directory, and the receipt is at the bottom of it.
--
-- The undo is not symmetrical, and the last check pins that. niwa
-- reverses a mise tool with `unuse`, which takes it out of the global
-- config and leaves the downloaded version on disk. The npm receipt
-- goes, the mise one stays.
return scenario {
	name = "npm-and-mise-batch-into-one-invocation",
	cites = { "C03-20", "C05-10", "C07-26", "C09-04" },
	base = "lived-in",
	only = "stub",

	retires = { "05.1", "05.2", "05.3", "05.4", "05.5", "05.6", "05.7" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			niwa.npm.global { "@biomejs/biome", "typescript" }
			niwa.mise.tool { node = "lts", rust = "stable" }
		]],

		-- 2 · a machine that has npm and mise on it has their trees
		sh [[mkdir -p $HOME/.npm-global/lib/node_modules $HOME/.local/share/mise/installs]],

		-- 3 · what a toolchain spec resolves to today is the lock's,
		-- and a declaration with no pin is a doctor failure
		run "niwa update",

		-- 4 · both providers land
		run "niwa apply --yes",

		-- 5, 6 · each provider was asked once, for its whole list
		expect.calls("npm install -g @biomejs/biome typescript"):count(1),
		expect.calls("mise use --global node@1.0.0 rust@1.0.0"):count(1),

		-- 7 · the scoped package's receipt is its own package.json
		expect.file("~/.npm-global/lib/node_modules/@biomejs/biome/package.json"):exists(),

		-- 8 · mise's receipt is the install directory
		expect.file("~/.local/share/mise/installs/node/1.0.0"):exists(),

		-- 9 · and the machine reads converged straight after
		run "niwa plan",

		-- 10 · undo unwinds through both providers, one call per name
		run "niwa undo --yes",
		expect.calls("npm uninstall -g"):count(2),
		expect.calls("mise unuse --global"):count(2),

		-- 11, 12 · npm takes its receipt away and mise keeps its
		--          download, which is the asymmetry src/mise.rs
		--          accepts: presence is by filesystem, and nothing
		--          niwa does deletes a download
		expect.file("~/.npm-global/lib/node_modules/typescript"):absent(),
		expect.file("~/.local/share/mise/installs/node/1.0.0"):exists(),
	},
}
