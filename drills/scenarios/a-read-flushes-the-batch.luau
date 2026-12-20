--!strict
-- The config reads one result's own field. That read has to be
-- answered, so the batch it is waiting on is flushed first, and the
-- packages declared after it go in a second invocation of their own.
return scenario {
	name = "a-read-flushes-the-batch",
	cites = { "C05-07", "C07-29", "C11-01" },
	base = "lived-in",
	only = "stub",

	retires = { "03.5", "03.6", "03.7" },

	steps = {
		-- 1
		given.config [[
			local niwa = require("@niwa")
			local first = niwa.brew.formula "neovim"
			-- The barrier: reading the field is what flushes the
			-- batch. The branch is what pins the answer, and it is
			-- the last step of the machine that takes it. The law
			-- pass reads this config again on a converged machine,
			-- where the install changed nothing and the file is
			-- declared by nobody.
			if first.changed then
				niwa.file("~/.changed-was-true", { content = "the first install ran\n" })
			end
			niwa.brew.formula { "fd", "jq" }
		]],

		-- 2
		run "niwa apply --yes",

		-- 3 · two invocations, and no more
		expect.calls("brew install"):count(2),

		-- 4, 5 · the first carried only the package that was read
		expect.calls("brew install neovim"):count(1),
		expect.calls("brew install fd jq"):count(1),

		-- 6 · in the order the config wrote them
		expect.calls("brew install neovim"):before("brew install fd jq"),

		-- 7 · the field the config read said the install ran
		expect.file("~/.changed-was-true"):exists(),
	},
}
