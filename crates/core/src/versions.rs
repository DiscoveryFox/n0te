//! Versions of documents (Loro version vectors, as [`crate::notebook::Notebook::version`] and
//! [`crate::sheet::Sheet::version`] encode them): comparing them, and bringing a document back
//! to an earlier one (restoring a backup in place).

use loro::{LoroDoc, VersionVector};

use crate::error::{Error, Result};

fn decode(v: &[u8]) -> Result<VersionVector> {
    if v.is_empty() {
        return Ok(VersionVector::default());
    }
    VersionVector::decode(v).map_err(|e| Error::Format(e.to_string()))
}

/// Whether a copy at version `have` holds everything of version `want` (then importing a copy
/// at `want` would add nothing). An empty `want` is included in anything; damaged versions
/// count as not included (so the document is fetched rather than skipped).
pub fn includes(have: &[u8], want: &[u8]) -> bool {
    match (decode(have), decode(want)) {
        (Ok(h), Ok(w)) => h.includes_vv(&w),
        _ => false,
    }
}

/// Whether `v` is a version the document can be brought back to (its history holds it).
pub(crate) fn holds(doc: &LoroDoc, v: &[u8]) -> bool {
    decode(v).is_ok_and(|vv| doc.oplog_vv().includes_vv(&vv))
}

/// Brings `doc` back to version `v` with new operations (so every device that merges them
/// follows), committed under `origin`. Returns whether the document's state changed.
pub(crate) fn revert(doc: &LoroDoc, v: &[u8], origin: &str) -> Result<bool> {
    let vv = decode(v)?;
    if !doc.oplog_vv().includes_vv(&vv) {
        return Err(Error::Invalid("this copy's history doesn't reach that version".into()));
    }
    let to = doc.try_vv_to_frontiers(&vv)?;
    // Compared by value: reverting to the state a document already has may still record
    // (empty) operations. Restoring is rare, so the full comparison costs nothing that matters.
    let before = doc.get_deep_value();
    doc.revert_to(&to)?;
    doc.set_next_commit_origin(origin);
    doc.commit();
    Ok(doc.get_deep_value() != before)
}

#[cfg(test)]
mod tests {
    use super::*;
    use loro::ToJson;

    #[test]
    fn includes_compares_version_vectors() {
        let a = LoroDoc::new();
        a.set_peer_id(1).unwrap();
        a.get_map("m").insert("x", 1).unwrap();
        a.commit();
        let v1 = a.oplog_vv().encode();
        a.get_map("m").insert("y", 2).unwrap();
        a.commit();
        let v2 = a.oplog_vv().encode();
        assert!(includes(&v2, &v1));
        assert!(!includes(&v1, &v2));
        assert!(includes(&v1, &[]), "empty is included in anything");
        assert!(!includes(&v1, b"garbage"), "damaged counts as not included");

        let b = LoroDoc::new();
        b.set_peer_id(2).unwrap();
        b.get_map("m").insert("z", 3).unwrap();
        b.commit();
        let vb = b.oplog_vv().encode();
        assert!(!includes(&v2, &vb) && !includes(&vb, &v2), "concurrent versions");
    }

    #[test]
    fn revert_brings_back_an_earlier_state_as_new_operations() {
        let a = LoroDoc::new();
        a.set_peer_id(1).unwrap();
        let m = a.get_map("m");
        m.insert("x", 1).unwrap();
        a.commit();
        let v1 = a.oplog_vv().encode();
        m.insert("x", 2).unwrap();
        m.insert("y", 3).unwrap();
        a.commit();

        // Another replica that has everything follows the revert by merging it.
        let b = LoroDoc::new();
        b.import(&a.export(loro::ExportMode::Snapshot).unwrap()).unwrap();
        assert!(holds(&a, &v1));
        assert!(revert(&a, &v1, "restore").unwrap());
        assert_eq!(a.get_deep_value().to_json_value(), serde_json::json!({"m": {"x": 1}}));
        b.import(&a.export(loro::ExportMode::updates(&b.oplog_vv())).unwrap()).unwrap();
        assert_eq!(b.get_deep_value().to_json_value(), serde_json::json!({"m": {"x": 1}}));
        assert!(!revert(&a, &v1, "restore").unwrap(), "already there");

        // A version this copy never had can't be reverted to.
        let c = LoroDoc::new();
        c.set_peer_id(9).unwrap();
        c.get_map("m").insert("q", 1).unwrap();
        c.commit();
        assert!(!holds(&a, &c.oplog_vv().encode()));
        assert!(revert(&a, &c.oplog_vv().encode(), "restore").is_err());

        // Back to nothing at all.
        assert!(revert(&a, &[], "restore").unwrap());
        assert_eq!(a.get_deep_value().to_json_value(), serde_json::json!({"m": {}}));
    }
}
