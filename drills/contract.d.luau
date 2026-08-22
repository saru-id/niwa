--!strict
-- Type definitions for drill contract files.
--
-- An editor's Luau language server reads this to complete and check a
-- contract as it is typed. No gate runs one, though: the runner never
-- executes this file, and no luau-analyze passes over drills/. What
-- holds a contract to these types is `contract.rs`, which reads the
-- table the file returns and refuses an unknown word. The vocabulary
-- lives there, in Rust, and this file mirrors it. A mirror that drifts
-- is what `dialect.rs` catches, holding the two together on every
-- `make check`.

-- A condition a clause is chosen by. There are two: `otherwise`, and
-- whether a fixture's list holds a word.
export type Predicate = { kind: string }

-- What answering an entry does to the machine. `fs.write` lays the
-- file niwa goes looking for afterwards, and `fs.remove` takes one
-- away again.
export type Effect = { kind: string }

-- What a tool says, what it exits with, and what it leaves behind.
-- `exit` defaults to 0 and both streams default to empty.
--
-- A stream may name a fact about the machine it runs on. `{home}` is
-- the machine's home directory, `{uid}` the user id that owns it,
-- which is the number niwa itself derives launchd targets from, and
-- `{brew_prefix}` the package prefix the machine's environment points
-- at. Every fixture is a fact too: one that is a single word stands
-- for that word, and a list stands for its words one per line. So is
-- any placeholder that bound one word. A brace pair holding anything
-- else is text, so a receipt's own JSON needs no escaping.
export type Respond = {
	exit: number?,
	stdout: string?,
	stderr: string?,
	effect: { Effect }?,
}

-- What a wounded tool says. A refusal is a tool speaking failure, not
-- answering, so it lays no effect: `Respond` without the `effect`.
export type Refusal = {
	exit: number?,
	stdout: string?,
	stderr: string?,
}

-- One conditional answer. The first clause whose condition holds
-- speaks for the whole invocation, and the last condition is always
-- `otherwise`.
export type RespondClause = {
	when: Predicate,
	exit: number?,
	stdout: string?,
	stderr: string?,
	effect: { Effect }?,
}

-- One item's outcome inside a batched invocation, where `{item}` is
-- the word being answered about, and `{item_tail}` is what the
-- entry's `split` cut off the end of it. A failed item speaks on
-- stderr and leaves nothing behind; the rest lay their effects.
export type ItemClause = {
	when: Predicate,
	failed: boolean?,
	stderr: string?,
	effect: { Effect }?,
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
-- no whitespace and no leading dash, so it may still be qualified,
-- as a tap or a backend qualifies one. A word a kind refuses is a
-- word the entry does not hold, so another entry may hold it.
--
-- An entry answers one of two ways. `respond` answers for the whole
-- invocation, either outright or as a list of clauses. `each` names
-- the label whose words are answered about one at a time, `item`
-- holds the clauses, and `exit` gives the code for all of them.
-- `split` cuts each of those words in two, so `node@lts` answers as
-- a tool and a version.
export type Entry = {
	name: string,
	cite: string,
	argv: { string },
	types: { [string]: string }?,
	respond: (Respond | { RespondClause })?,
	each: string?,
	split: string?,
	item: { ItemClause }?,
	exit: { ok: number, any_failed: number }?,
}

-- One environment variable a machine runs niwa under, and the niwa
-- code that reads it. Cited like an entry, and frozen like one. A knob
-- with a `value` is set on every machine; one without it is set only
-- by the scenarios that name it, because no one number suits them all.
export type Knob = {
	name: string,
	cite: string,
	value: string?,
}

-- Every invocation niwa is allowed to make of one tool. `tool` is the
-- file's own stem, and the name the shim is symlinked as.
--
-- `fixtures` are the tool's named facts: a single word an answer is
-- written from, or a list a condition tests against. `refusals` are
-- the words a wounded tool says, one per behavior that speaks:
-- `locked`, `denied` and `garbage`. A file with no entries answers
-- nothing and nothing links to it.
export type Contract = {
	tool: string,
	fixtures: { [string]: string | { string } }?,
	refusals: { [string]: Refusal }?,
	entries: { Entry }?,
	knobs: { Knob }?,
}

declare function contract(held: Contract): Contract
declare function entry(held: Entry): Entry
declare function knob(held: Knob): Knob

-- Does that fixture's list hold this word?
declare function fixture_holds(fixture: string, value: string): Predicate

-- Always. Every list of clauses ends here.
declare otherwise: Predicate

-- What an answer leaves on the machine, and what it takes off it.
declare fs: {
	write: (path: string, content: string) -> Effect,
	remove: (path: string) -> Effect,
}
