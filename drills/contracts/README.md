# Contracts

One Luau file per tool. Each holds every invocation niwa makes of that
tool, the niwa code that makes it, and the answer it gets. The file's
stem is the tool's name, and a machine links that name to the shim,
which answers from here.

## The file that names no tool

`knobs.luau` holds no invocation. It lists the environment variables
every scenario machine runs niwa under, each with the niwa code that
reads it, so a knob is cited and frozen the way an entry is. A file
with no entries answers nothing, and nothing on a machine links to
it.

## The installer's tools

`install.sh` is not niwa, and every tool it spawns has a file here all
the same. It is the first thing a person runs, and a scenario that ran
it against the developer's own `curl` and `git` would be proving day
one against the developer's own network. Those entries cite
`install.sh:<line>` rather than `path:symbol`, because a shell script
has no symbols; the freeze test holds the line to still naming the
tool.

The boundary is the shell's own kit. `cat`, `chmod`, `grep`, `mkdir`,
`mktemp`, `mv`, `printf`, `rm`, `sleep` and `tee` have no file here.
The installer reaches those to move its own temporary directory
around, not to ask the world for anything, and a machine resolves each
of them past the shims to the real one in `/bin` or `/usr/bin`. The
list lives in `drills/runner/src/harvest.rs` as `INTERIOR`, and
`drills harvest --check` reads `install.sh` and refuses any tool in
neither place.

## What a real tool's own children are

The ledger holds niwa's direct surface and nothing under it. On a real
machine every tool is a symlink to the shim, and the shim writes the
call down and hands it to the real tool with the shim directory taken
off the PATH first. So `curl` runs as itself, and whatever `curl` or
`git` spawns resolves past the machine's shims to the real tool and
writes no line at all.

That is the same mechanism the harvest uses, and it is why a contract
covers the invocations niwa makes rather than every process a machine
ran. `drills/runner/src/shim.rs` holds it, in `pass` and `without`,
with the test that says the handed-back PATH no longer names the
machine's own bin.

## The tool that has no contract

The editor has no file here and can never have one. `src/verbs/pull.rs`
runs whatever `$EDITOR` names, so the tool is the reader's own choice
and no argv shape can hold it. A scenario that opens the editor reaches
a name nothing inventories, and the shim refuses it.

A tool a user command names is different: it can have a contract, and
it needs one. `docs/testing.md` says which shapes the drills reach
that way.
