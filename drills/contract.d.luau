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
-- `argv` is the words after the tool's own name. A literal matches
-- exactly and positionally. `{label}` binds one word; `{label...}`
-- binds the rest and is legal only as the last word. `cite` is
-- `path:symbol`, naming the niwa code that makes the call; a cite
-- that no longer resolves is a red gate.
--
-- `types` gives a placeholder's kind by label. A label with no entry
-- binds "any", one word whatever it says. "name" is a package name:
-- no slash, no whitespace, no leading dash. A word a kind refuses is
-- a word the entry does not hold, so another entry may hold it.
export type Entry = {
	name: string,
	cite: string,
	argv: { string },
	types: { [string]: string }?,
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
