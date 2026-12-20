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

-- A condition a clause is chosen by. There are three: `otherwise`,
-- whether a fixture's list holds a word, and whether a path on the
-- machine leads to something.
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
-- which is the number niwa itself derives launchd targets from,
-- `{brew_prefix}` the package prefix the machine's environment points
-- at, `{remotes}` the directory a hand step lays a repository in for a
-- forwarded git to reach as upstream, `{root}` the directory the
-- whole machine stands in, `{host}` the name the machine answers to,
-- and `{hardware}` its hardware id. The machines of one scenario share
-- `{remotes}` and `{uid}` and differ in the rest. Every fixture is a fact too: one
-- that is a single word stands for that word, and a list stands for
-- its words one per line. So is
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
-- An entry answers one of three ways. `respond` answers for the whole
-- invocation, either outright or as a list of clauses. `each` names
-- the label whose words are answered about one at a time, `item`
-- holds the clauses, and `exit` gives the code for all of them.
-- `split` cuts each of those words in two, so `node@lts` answers as
-- a tool and a version. `forwarded = true` hands the call to the
-- contract's `forward` program, which answers for it.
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
	forwarded: boolean?,
}

-- The real program a tool's forwarded entries hand their calls to.
-- `program` is an absolute path. `env` is set over the machine's own
-- environment, and each value may name the machine's facts. git's
-- keeps out the person's own config and every transport but a local
-- file. A hand step can still add config of its own, on git's command
-- line or in a variable `env` does not set.
export type Forward = {
	program: string,
	env: { [string]: string },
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
-- nothing and nothing links to it. `forward` names the real program a
-- forwarded entry hands its call to. A call the scenario's own hand
-- makes to a tool with a `forward` is handed over too, whatever its
-- argv.
--
-- `interior = true` marks a tool a config asked for and niwa never
-- spawns itself. A user command may name it, and each of its entries
-- cites the config line that reaches it, as `path.luau:line`. Every
-- other entry cites niwa's own code and never a config.
export type Contract = {
	tool: string,
	fixtures: { [string]: string | { string } }?,
	refusals: { [string]: Refusal }?,
	entries: { Entry }?,
	knobs: { Knob }?,
	forward: Forward?,
	interior: boolean?,
}

declare function contract(held: Contract): Contract
declare function entry(held: Entry): Entry
declare function knob(held: Knob): Knob

-- Does that fixture's list hold this word?
declare function fixture_holds(fixture: string, value: string): Predicate

-- Does this path lead to something when the call comes? A link counts
-- only when what it points at stands, so a dangling link answers no.
-- The path may name the machine's facts. A hand step lays a marker there to put
-- the machine in a state the tool answers for differently.
declare function laid(path: string): Predicate

-- Always. Every list of clauses ends here.
declare otherwise: Predicate

-- What an answer leaves on the machine, and what it takes off it.
declare fs: {
	write: (path: string, content: string) -> Effect,
	remove: (path: string) -> Effect,
}
