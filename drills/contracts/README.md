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

## The tool that has no contract

The editor has no file here and can never have one. `src/verbs/pull.rs`
runs whatever `$EDITOR` names, so the tool is the reader's own choice
and no argv shape can hold it. A scenario that opens the editor reaches
a name nothing inventories, and the shim refuses it.

A tool a user command names is different: it can have a contract, and
it needs one. `docs/testing.md` says which shapes the drills reach
that way.
