//! The laws: what must hold on a machine after a scenario's last
//! step, whatever that scenario was about.
//!
//! A scenario asserts what it came to assert. A law asserts what
//! every machine owes, and it is bound to the claims matrix rows it
//! comes from: a law is never stricter than the rows' own words.

pub mod snapshot;
