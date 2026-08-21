//! The macOS preferences provider. niwa reads and writes plists
//! directly; it never shells out to the `defaults` tool. Both halves
//! of the conversion pair live here, beside the compare and the
//! write, so every module that touches a preference goes through one
//! door.

use std::path::PathBuf;

use crate::model::action::Action;
use crate::model::{Declaration, Kind, Value};
use crate::paths::Paths;

/// Where a preference domain lives on disk.
pub fn domain_path(paths: &Paths, domain: &str) -> PathBuf {
    domain.strip_prefix('/').map_or_else(
        || {
            if domain == "NSGlobalDomain" {
                paths
                    .home
                    .join("Library/Preferences/.GlobalPreferences.plist")
            } else {
                paths
                    .home
                    .join(format!("Library/Preferences/{domain}.plist"))
            }
        },
        |rest| PathBuf::from(format!("/{rest}.plist")),
    )
}

/// Canonicalize a plist value into the model's shape. Dates and raw
/// data cannot be declared from a config, so they render as opaque
/// strings and always read as a difference.
pub fn plist_to_value(value: &plist::Value) -> Value {
    match value {
        plist::Value::Boolean(b) => Value::Bool(*b),
        plist::Value::Integer(i) => i
            .as_signed()
            .map_or_else(|| Value::Str(i.to_string()), Value::Int),
        plist::Value::Real(r) => {
            if r.fract() == 0.0 && r.abs() < 9_007_199_254_740_992.0 {
                #[allow(
                    clippy::cast_possible_truncation,
                    reason = "the fract check proves the cast is exact"
                )]
                Value::Int(*r as i64)
            } else {
                Value::Float(*r)
            }
        }
        plist::Value::String(s) => Value::Str(s.clone()),
        plist::Value::Array(items) => Value::List(items.iter().map(plist_to_value).collect()),
        plist::Value::Dictionary(dict) => Value::Map(
            dict.iter()
                .map(|(key, value)| (key.clone(), plist_to_value(value)))
                .collect(),
        ),
        other => Value::Str(format!("{other:?}")),
    }
}

/// The model's shape back into a plist, for writes.
/// Finder view styles: the sugar's readable names and the codes the
/// plist stores. One table, read in both directions.
pub const FINDER_VIEWS: [(&str, &str); 4] = [
    ("list", "Nlsv"),
    ("icon", "icnv"),
    ("column", "clmv"),
    ("gallery", "glyv"),
];

pub fn value_to_plist(value: &Value) -> plist::Value {
    match value {
        Value::Bool(b) => plist::Value::Boolean(*b),
        Value::Int(i) => plist::Value::Integer((*i).into()),
        Value::Float(f) => plist::Value::Real(*f),
        Value::Str(s) => plist::Value::String(s.clone()),
        Value::List(items) => plist::Value::Array(items.iter().map(value_to_plist).collect()),
        Value::Map(fields) => plist::Value::Dictionary(
            fields
                .iter()
                .map(|(key, value)| (key.clone(), value_to_plist(value)))
                .collect(),
        ),
    }
}

/// Compare one declared key with the domain's live plist.
pub fn compare(declaration: &Declaration, paths: &Paths) -> Action {
    let Value::Map(fields) = &declaration.spec else {
        return Action::Unchecked;
    };
    let Some(declared) = fields.get("value") else {
        return Action::Unchecked;
    };
    let Some((domain, key)) = declaration.identity.key.split_once(':') else {
        return Action::Unchecked;
    };

    let store = domain_path(paths, domain);
    let Ok(root) = plist::Value::from_file(&store) else {
        // No preference file yet: the key does not exist.
        return Action::Create;
    };
    let actual = root
        .as_dictionary()
        .and_then(|dict| dict.get(key))
        .map(plist_to_value);

    match actual {
        None => Action::Create,
        Some(actual) if &actual == declared => Action::InSync,
        Some(actual) => Action::Change {
            detail: format!(
                "{} → {}",
                crate::plan::render_value(&actual),
                crate::plan::render_value(declared)
            ),
        },
    }
}

/// The process a defaults declaration asks to bounce after its write,
/// when it names one.
pub fn restart_target(declaration: &Declaration) -> Option<String> {
    if !matches!(declaration.identity.kind, Kind::Defaults) {
        return None;
    }
    let Value::Map(fields) = &declaration.spec else {
        return None;
    };
    match fields.get("restart") {
        Some(Value::Str(target)) => Some(target.clone()),
        _ => None,
    }
}

/// One read-modify-write for a domain's plist file, rendered binary
/// and written atomically. Orphan removal and undo both edit through
/// here.
///
/// An edit that empties the domain takes the file with it. `compare`
/// answers Create for a file that is not there and for a file that is
/// there without the key, so niwa can never tell an emptied plist
/// from no plist and would leave it standing forever. Removing it is
/// what leaves the machine the shape it had before the write.
///
/// A domain spelled with a leading slash is an absolute path rather
/// than a name under the home, so this removal reaches files outside
/// the home, `/Library` among them. `domain_path` draws that line.
pub fn edit_domain(
    store: &std::path::Path,
    edit: impl FnOnce(&mut plist::Dictionary),
) -> Result<(), crate::error::Error> {
    let mut root = plist::Value::from_file(store)
        .ok()
        .and_then(plist::Value::into_dictionary)
        .unwrap_or_default();
    edit(&mut root);
    if root.is_empty() {
        return match std::fs::remove_file(store) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(crate::error::Error::apply(
                "removing the empty preference file",
                error,
            )),
        };
    }
    let mut rendered = Vec::new();
    plist::Value::Dictionary(root)
        .to_writer_binary(&mut rendered)
        .map_err(|error| crate::error::Error::apply("rendering the preference file", error))?;
    crate::util::write_atomic(store, &rendered, None, false)
        .map_err(|error| crate::error::Error::apply("writing the preference file", error))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

    fn domain(directory: &std::path::Path, keys: &[(&str, i64)]) -> PathBuf {
        let store = directory.join("dev.drill.settings.plist");
        let mut root = plist::Dictionary::new();
        for (key, value) in keys {
            root.insert((*key).to_string(), plist::Value::Integer((*value).into()));
        }
        plist::Value::Dictionary(root)
            .to_file_binary(&store)
            .unwrap();
        store
    }

    /// A domain with keys left in it keeps its file.
    #[test]
    fn an_edit_that_leaves_a_key_writes_the_domain_back() {
        let directory = tempfile::tempdir().unwrap();
        let store = domain(directory.path(), &[("keep", 1), ("size", 12)]);
        edit_domain(&store, |root| {
            root.remove("size");
        })
        .unwrap();
        let root = plist::Value::from_file(&store)
            .unwrap()
            .into_dictionary()
            .unwrap();
        assert_eq!(root.len(), 1);
        assert!(root.contains_key("keep"));
    }

    /// A domain with no keys is a domain that is not there, so the
    /// file goes with the last key. Undoing the write that invented a
    /// domain has to leave the machine without it.
    #[test]
    fn an_edit_that_empties_a_domain_takes_the_file_with_it() {
        let directory = tempfile::tempdir().unwrap();
        let store = domain(directory.path(), &[("keep", 1)]);
        edit_domain(&store, |root| {
            root.remove("keep");
        })
        .unwrap();
        assert!(!store.exists());
    }

    /// A domain that was already gone is already as the edit wants
    /// it, and saying so twice is not an error.
    #[test]
    fn an_edit_of_a_domain_that_is_not_there_is_no_trouble() {
        let directory = tempfile::tempdir().unwrap();
        let store = directory.path().join("dev.drill.absent.plist");
        edit_domain(&store, |root| {
            root.remove("keep");
        })
        .unwrap();
        assert!(!store.exists());
    }
}
