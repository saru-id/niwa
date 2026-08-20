--!strict
-- Type definitions for drill contract files.
--
-- A Luau language server reads this as a definitions file; the runner
-- never executes it. The vocabulary the runner installs is written
-- here and nowhere else, so an unknown word is a type error in the
-- editor before it is a runtime error.

-- What a tool says and what it exits with. `exit` defaults to 0 and
-- both streams default to empty.
export type Respond = {
	exit: number?,
	stdout: string?,
	stderr: string?,
}

-- One invocation shape, and the answer it gets.
--
-- `argv` is the words after the tool's own name, matched exactly and
-- positionally. `cite` is `path:symbol`, naming the niwa code that
-- makes the call; a cite that no longer resolves is a red gate.
export type Entry = {
	name: string,
	cite: string,
	argv: { string },
	respond: Respond,
}

-- Every invocation niwa is allowed to make of one tool. `tool` is the
-- file's own stem, and the name the shim is symlinked as.
export type Contract = {
	tool: string,
	entries: { Entry },
}

declare function contract(held: Contract): Contract
declare function entry(held: Entry): Entry
