//! Limited Edition Alpha's card table (`CardDb::alpha`): the set's list and its identity space.

use std::collections::HashSet;

use engine::az::identity::{self, Space, ALPHA_CAP, UNKNOWN};
use engine::db::CardDb;
use engine::ids::DefId;

fn manifest() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The registry is the whole set (the pool's 290 records), each card once; every card of the IR has
/// a line.
#[test]
fn the_registry_is_the_set() {
    let text = std::fs::read_to_string(manifest().join("../ir/data/alpha.json")).unwrap();
    let pool: serde_json::Value = serde_json::from_str(&text).unwrap();
    let set: HashSet<&str> = pool.as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    let reg = identity::alpha_registry();
    assert_eq!((reg.len(), set.len()), (290, 290));
    assert_eq!(reg.iter().copied().collect::<HashSet<_>>(), set);
    for c in &engine::db::load_alpha_document().cards {
        assert!(set.contains(c.name.as_str()), "{} is not an Alpha card", c.name);
    }
}

/// Every definition of the table has an identity of the Alpha space, none is `UNKNOWN`, and two
/// cards or token kinds never share one (`MTGZ_WRITE_TOKENS=1` appends the missing token keys).
#[test]
fn every_definition_has_an_identity() {
    let db = CardDb::alpha();
    assert_eq!(identity::space_of(db), Space::Alpha);
    for other in [CardDb::cube(), CardDb::constructed()] {
        assert_eq!(identity::space_of(other), Space::Cube);
    }
    let (reg, treg) = (identity::alpha_registry(), identity::alpha_token_registry());
    let keyed = |i: usize| {
        let d = db.def(i as DefId);
        d.front.is_none() && !d.emblem && (d.token || d.rules || d.name.is_empty())
    };
    let mut missing: Vec<String> = Vec::new();
    for i in (0..db.len()).filter(|&i| keyed(i)) {
        let k = identity::token_key(db, db.def(i as DefId));
        if !treg.contains(&k.as_str()) && !missing.contains(&k) {
            missing.push(k);
        }
    }
    if !missing.is_empty() && std::env::var("MTGZ_WRITE_TOKENS").is_ok_and(|v| v == "1") {
        let path = manifest().join("src/az/alpha_tokens.txt");
        let mut text = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        missing.iter().for_each(|k| text.push_str(&format!("{k}\n")));
        std::fs::write(&path, text).unwrap();
        panic!("appended {missing:?} to {}: rebuild and rerun", path.display());
    }
    assert!(missing.is_empty(), "unregistered Alpha tokens (MTGZ_WRITE_TOKENS=1 cargo test -p engine --test misc_suite alpha_set::): {missing:?}");
    assert_eq!(treg.iter().collect::<HashSet<_>>().len(), treg.len(), "a token key twice");
    let ids = identity::identities(db);
    for i in 0..db.len() {
        let (d, id) = (db.def(i as DefId), ids[i] as usize);
        assert_ne!(id, UNKNOWN as usize, "{:?} ({i}) has no Alpha identity", d.name);
        if keyed(i) {
            assert_eq!(treg[id - ALPHA_CAP], identity::token_key(db, d));
        } else if d.front.is_none() && !d.emblem {
            assert_eq!(reg[id], d.name);
        }
    }
}
