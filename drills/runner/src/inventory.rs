//! The compiled contracts: what the runner writes onto a machine and
//! what the shim reads back there.
//!
//! Both binaries hold this file, so the shape a scenario runs against
//! is written once. The runner compiles `drills/contracts/*.luau`
//! into it; the shim never sees Luau at all.

use serde::{Deserialize, Serialize};

/// A harvest machine's control file. Its presence is what puts the
/// shim in record mode: there is no inventory to answer from yet, so
/// every call is written down and passed on to the real tool.
#[derive(Serialize, Deserialize)]
pub struct Record {
    /// The binary the wrapper hands the run to.
    pub niwa: String,
    /// The shim itself, named so the wrapper links to a path that
    /// outlives any copy of the shim a drill makes and deletes.
    pub shim: String,
}

/// Every tool a machine answers for.
#[derive(Serialize, Deserialize)]
pub struct Inventory {
    pub tools: Vec<Tool>,
}

/// One tool, and every invocation of it niwa is allowed to make.
#[derive(Serialize, Deserialize)]
pub struct Tool {
    pub name: String,
    pub entries: Vec<Entry>,
}

/// One invocation shape, and the answer it gets.
#[derive(Serialize, Deserialize)]
pub struct Entry {
    /// The entry's own name, so a report can point at one line of one
    /// contract file rather than at the file.
    pub name: String,
    /// `path:symbol`: the niwa code that makes this call. A cite that
    /// no longer resolves is a red gate, which is what keeps the
    /// inventory a description of niwa and not a wish.
    pub cite: String,
    /// The arguments after the tool's own name.
    pub argv: Vec<String>,
    pub respond: Respond,
}

impl Entry {
    /// Does this entry hold that invocation? Words match exactly and
    /// positionally.
    pub fn holds(&self, args: &[String]) -> bool {
        self.argv == args
    }
}

/// What the tool says and what it exits with.
#[derive(Serialize, Deserialize)]
pub struct Respond {
    pub exit: u8,
    pub stdout: String,
    pub stderr: String,
}
