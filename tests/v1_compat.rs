// Independent v1 reference used as a compatibility oracle.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use toolseal::{
    create_lock, diff_catalogs, fingerprint_tools, parse_catalog, parse_lock, verify_lock,
};

fn reference(tools: &[Value]) -> String {
    fn canonical(value: &Value) -> Value {
        match value {
            Value::Object(object) => {
                let entries: std::collections::BTreeMap<_, _> = object
                    .iter()
                    .map(|(key, val)| (key.clone(), canonical(val)))
                    .collect();
                Value::Object(entries.into_iter().collect())
            }
            Value::Array(array) => Value::Array(array.iter().map(canonical).collect()),
            value => value.clone(),
        }
    }
    let mut sorted = tools.to_vec();
    sorted.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    let envelope = canonical(&json!({"format": "toolseal/catalog/v1", "tools": sorted}));
    format!(
        "sha256:{:x}",
        Sha256::digest(serde_json::to_vec(&envelope).unwrap())
    )
}

#[test]
fn equivalent_envelopes_have_the_same_v1_digest() {
    for count in 0..80 {
        let tools = (0..count)
            .rev()
            .map(|i| {
                json!({
                    "name": format!("工具_{i:04}"),
                    "inputSchema": {"z": [i, false, null, {"b": "\\n🦀", "a": [2, 1]}],
                                    "a": {"é": -0.0, "a": 0.3333333}},
                    "description": "a\n\u{0000}\r\"<&"
                })
            })
            .collect::<Vec<_>>();
        let expected = reference(&tools);
        for input in [
            json!(tools),
            json!({"tools": tools}),
            json!({"result": {"tools": tools}, "id": 70, "jsonrpc": "2.0"}),
        ] {
            let parsed = parse_catalog(&input.to_string()).unwrap();
            assert_eq!(
                fingerprint_tools(&parsed).unwrap().prefixed_digest(),
                expected
            );
            assert_eq!(create_lock(&parsed).unwrap().fingerprint, expected);
        }
        assert_eq!(
            fingerprint_tools(&tools).unwrap().prefixed_digest(),
            expected
        );
    }
}

#[test]
fn signed_zero_is_not_a_digest_cache_hit() {
    let base = [json!({"name": "example", "default": -0.0})];
    let observed = [json!({"name": "example", "default": 0.0})];
    let lock = create_lock(&base).unwrap();
    let outcome = verify_lock(&lock, &observed).unwrap();
    assert_ne!(outcome.observed_fingerprint, lock.fingerprint);
    assert!(!outcome.matches);
}

#[test]
fn drift_and_tampering_keep_their_existing_contract() {
    let old = [
        json!({"name": "z_removed"}),
        json!({"name": "change", "inputSchema": [1, 2], "description": "old"}),
        json!({"name": "stable"}),
    ];
    let new = [
        json!({"name": "stable"}),
        json!({"name": "change", "inputSchema": [2, 1], "description": "new", "x":true}),
        json!({"name": "a_added"}),
    ];
    let diff = diff_catalogs(&old, &new).unwrap();
    assert_eq!(diff.added, ["a_added"]);
    assert_eq!(diff.removed, ["z_removed"]);
    assert_eq!(diff.changed[0].name, "change");
    assert_eq!(diff.changed[0].fields, ["description", "inputSchema", "x"]);
    let mut lock = create_lock(&old).unwrap();
    assert_eq!(verify_lock(&lock, &new).unwrap().diff, diff);
    lock.fingerprint = format!("sha256:{}", "0".repeat(64));
    assert!(verify_lock(&lock, &new).is_err());
    assert!(parse_lock(&serde_json::to_string(&lock).unwrap()).is_err());
}

#[test]
fn borrowed_value_path_has_the_same_digest_and_error_order() {
    let tools = [
        json!({"name": "z", "inputSchema": {"z": {"z": 1, "a": 2}, "a": 1}}),
        json!({"name": "a"}),
    ];
    assert_eq!(
        toolseal::fingerprint_values(&tools)
            .unwrap()
            .prefixed_digest(),
        reference(&tools),
    );
    let bad = [tools[0].clone(), tools[0].clone(), json!({"name": false})];
    assert!(matches!(
        toolseal::fingerprint_values(&bad),
        Err(toolseal::FingerprintError::MissingToolName { index: 2 })
    ));
}

#[test]
fn prepared_lock_still_reports_byte_level_drift() {
    use toolseal::PreparedLock;
    let base = [json!({"name": "a", "schema": {"z": [-0.0], "a": "text"}})];
    let equivalent =
        [serde_json::from_str(r#"{"schema":{"a":"text","z":[-0.0]},"name":"a"}"#).unwrap()];
    let plus_zero = [json!({"name": "a", "schema": {"z": [0.0], "a": "text"}})];
    let mut lock = create_lock(&base).unwrap();
    let prepared = PreparedLock::new(&lock).unwrap();
    assert!(prepared.verify(&equivalent).unwrap().matches);
    let drift = prepared.verify(&plus_zero).unwrap();
    assert!(!drift.matches);
    assert_eq!(drift.observed_fingerprint, reference(&plus_zero));
    assert_eq!(drift.diff, diff_catalogs(&base, &plus_zero).unwrap());
    assert_eq!(
        prepared.verify(&plus_zero).unwrap(),
        verify_lock(&lock, &plus_zero).unwrap()
    );
    lock.fingerprint = "sha256:bogus".to_owned();
    assert!(PreparedLock::new(&lock).is_err());
}

#[test]
fn prepared_lock_preserves_exact_number_and_array_semantics() {
    let candidates = [
        "0",
        "0.0",
        "-0.0",
        "0e0",
        "1",
        "1.0",
        "1e0",
        "-1",
        "18446744073709551615",
        "9007199254740992",
        "9007199254740993",
        "1e-308",
    ];
    for old in candidates {
        let a = [
            json!({"name":"a","inputSchema":{"array":[serde_json::from_str::<Value>(old).unwrap(),false]}}),
        ];
        let lock = create_lock(&a).unwrap();
        let prepared = toolseal::PreparedLock::new(&lock).unwrap();
        for new in candidates {
            let b = [
                json!({"name":"a","inputSchema":{"array":[serde_json::from_str::<Value>(new).unwrap(),false]}}),
            ];
            let verification = prepared.verify(&b).unwrap();
            let expected = reference(&b);
            assert_eq!(
                verification.observed_fingerprint, expected,
                "{old} and {new}"
            );
            assert_eq!(
                verification.matches,
                lock.fingerprint == expected,
                "{old} and {new}"
            );
        }
    }
}
