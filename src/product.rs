use std::{collections::BTreeSet, fmt};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    CATALOG_FORMAT, FingerprintError, NamedTool, fingerprint_sorted, fingerprint_values,
    normalize_tools, sorted_tools,
};

pub const LOCKFILE_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolSealLock {
    pub lock_version: u32,
    pub catalog_format: String,
    pub fingerprint: String,
    pub tool_count: usize,
    pub tools: Vec<Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChangedTool {
    pub name: String,
    pub fields: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CatalogDiff {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<ChangedTool>,
}

impl CatalogDiff {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Verification {
    pub matches: bool,
    pub expected_fingerprint: String,
    pub observed_fingerprint: String,
    pub diff: CatalogDiff,
}

#[derive(Debug)]
pub enum ToolSealError {
    Json(serde_json::Error),
    Fingerprint(FingerprintError),
    InvalidCatalog(&'static str),
    InvalidLock(String),
    UnsupportedLockVersion(u32),
    UnsupportedCatalogFormat(String),
}

impl fmt::Display for ToolSealError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(error) => write!(formatter, "invalid JSON: {error}"),
            Self::Fingerprint(error) => error.fmt(formatter),
            Self::InvalidCatalog(message) => {
                write!(formatter, "invalid MCP tool catalog: {message}")
            }
            Self::InvalidLock(message) => write!(formatter, "invalid ToolSeal lockfile: {message}"),
            Self::UnsupportedLockVersion(version) => {
                write!(
                    formatter,
                    "unsupported ToolSeal lockfile version: {version}"
                )
            }
            Self::UnsupportedCatalogFormat(format) => {
                write!(formatter, "unsupported ToolSeal catalog format: {format}")
            }
        }
    }
}

impl std::error::Error for ToolSealError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Json(error) => Some(error),
            Self::Fingerprint(error) => Some(error),
            Self::InvalidCatalog(_)
            | Self::InvalidLock(_)
            | Self::UnsupportedLockVersion(_)
            | Self::UnsupportedCatalogFormat(_) => None,
        }
    }
}

impl From<serde_json::Error> for ToolSealError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

impl From<FingerprintError> for ToolSealError {
    fn from(error: FingerprintError) -> Self {
        Self::Fingerprint(error)
    }
}

pub fn parse_catalog(input: &str) -> Result<Vec<Value>, ToolSealError> {
    let value: Value = serde_json::from_str(input)?;
    let tools = match value {
        Value::Array(tools) => tools,
        Value::Object(mut object) => {
            if let Some(Value::Array(tools)) = object.remove("tools") {
                tools
            } else if let Some(Value::Object(mut result)) = object.remove("result") {
                match result.remove("tools") {
                    Some(Value::Array(tools)) => tools,
                    _ => {
                        return Err(ToolSealError::InvalidCatalog(
                            "JSON-RPC result does not contain a tools array",
                        ));
                    }
                }
            } else {
                return Err(ToolSealError::InvalidCatalog(
                    "expected a tool array, a tools field, or a JSON-RPC result.tools field",
                ));
            }
        }
        _ => {
            return Err(ToolSealError::InvalidCatalog(
                "expected a JSON array or object",
            ));
        }
    };

    Ok(normalize_tools(tools)?)
}

pub fn create_lock(tools: &[Value]) -> Result<ToolSealLock, ToolSealError> {
    create_lock_owned(tools.to_vec())
}

/// Build a lock from an owned catalog without cloning the tool snapshot.
pub fn create_lock_owned(tools: Vec<Value>) -> Result<ToolSealLock, ToolSealError> {
    let tools = normalize_tools(tools)?;
    let fingerprint = fingerprint_values(&tools)?;

    Ok(ToolSealLock {
        lock_version: LOCKFILE_VERSION,
        catalog_format: CATALOG_FORMAT.to_string(),
        fingerprint: fingerprint.prefixed_digest(),
        tool_count: tools.len(),
        tools,
    })
}

pub fn parse_lock(input: &str) -> Result<ToolSealLock, ToolSealError> {
    let lock: ToolSealLock = serde_json::from_str(input)?;
    validate_lock(&lock)?;
    Ok(lock)
}

pub fn verify_lock(
    lock: &ToolSealLock,
    observed_tools: &[Value],
) -> Result<Verification, ToolSealError> {
    PreparedLock::new(lock)?.verify(observed_tools)
}

/// A validated, borrowed lock for checking multiple observed catalogs.
/// The original lock is immutable for the lifetime of this handle.
pub struct PreparedLock<'a> {
    fingerprint: &'a str,
    baseline: Vec<NamedTool<'a>>,
}

impl<'a> PreparedLock<'a> {
    pub fn new(lock: &'a ToolSealLock) -> Result<Self, ToolSealError> {
        let baseline = validate_lock(lock)?;
        Ok(Self {
            fingerprint: &lock.fingerprint,
            baseline,
        })
    }

    pub fn verify(&self, observed_tools: &[Value]) -> Result<Verification, ToolSealError> {
        let observed_tools = sorted_tools(observed_tools)?;
        let (diff, identical_bytes) = diff_sorted(&self.baseline, &observed_tools, true);
        // Reuse only the verified lock digest, and only for identical v1 bytes.
        // A semantic diff alone cannot distinguish 0.0 from -0.0.
        let observed = if identical_bytes {
            self.fingerprint.to_owned()
        } else {
            fingerprint_sorted(&observed_tools)?.prefixed_digest()
        };
        Ok(Verification {
            matches: self.fingerprint == observed && diff.is_empty(),
            expected_fingerprint: self.fingerprint.to_owned(),
            observed_fingerprint: observed,
            diff,
        })
    }
}

pub fn diff_catalogs(
    baseline_tools: &[Value],
    observed_tools: &[Value],
) -> Result<CatalogDiff, ToolSealError> {
    Ok(diff_sorted(
        &sorted_tools(baseline_tools)?,
        &sorted_tools(observed_tools)?,
        false,
    )
    .0)
}

fn diff_sorted(
    baseline: &[NamedTool<'_>],
    observed: &[NamedTool<'_>],
    verify: bool,
) -> (CatalogDiff, bool) {
    let mut identical = verify && baseline.len() == observed.len();
    let mut result = CatalogDiff {
        added: Vec::new(),
        removed: Vec::new(),
        changed: Vec::new(),
    };
    let (mut before, mut after) = (baseline.iter().peekable(), observed.iter().peekable());
    while let (Some(&(old_name, old_tool)), Some(&(new_name, new_tool))) =
        (before.peek().copied(), after.peek().copied())
    {
        use std::cmp::Ordering;
        match old_name.cmp(new_name) {
            Ordering::Less => {
                identical = false;
                result.removed.push(old_name.to_owned());
                before.next();
            }
            Ordering::Greater => {
                identical = false;
                result.added.push(new_name.to_owned());
                after.next();
            }
            Ordering::Equal => {
                if identical && canonical_eq(old_tool, new_tool) {
                    before.next();
                    after.next();
                    continue;
                }
                identical = false;
                if old_tool != new_tool {
                    result.changed.push(ChangedTool {
                        name: old_name.to_owned(),
                        fields: changed_top_level_fields(old_tool, new_tool),
                    });
                }
                before.next();
                after.next();
            }
        }
    }
    result
        .removed
        .extend(before.map(|(name, _)| (*name).to_owned()));
    result
        .added
        .extend(after.map(|(name, _)| (*name).to_owned()));
    (result, identical)
}

// Compare the JSON values that the v1 serializer represents with the same bytes.
fn canonical_eq(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Object(left), Value::Object(right)) => {
            if left.len() != right.len() {
                return false;
            }
            for ((lk, lv), (rk, rv)) in left.iter().zip(right) {
                if lk != rk {
                    // serde_json can preserve input order in dependent builds.
                    return left
                        .iter()
                        .all(|(k, l)| right.get(k).is_some_and(|r| canonical_eq(l, r)));
                }
                if !canonical_eq(lv, rv) {
                    return false;
                }
            }
            true
        }
        (Value::Array(left), Value::Array(right)) => {
            left.len() == right.len() && left.iter().zip(right).all(|(l, r)| canonical_eq(l, r))
        }
        (Value::Number(left), Value::Number(right)) => {
            // For equal default serde_json Numbers, signed float zero is the
            // only representational ambiguity. Under arbitrary_precision,
            // Number equality already compares the stored number string.
            left == right
                && (!left.is_f64()
                    || left.as_f64().map(f64::to_bits) == right.as_f64().map(f64::to_bits))
        }
        (Value::String(left), Value::String(right)) => left == right,
        (Value::Bool(left), Value::Bool(right)) => left == right,
        (Value::Null, Value::Null) => true,
        _ => false,
    }
}

fn validate_lock(lock: &ToolSealLock) -> Result<Vec<NamedTool<'_>>, ToolSealError> {
    if lock.lock_version != LOCKFILE_VERSION {
        return Err(ToolSealError::UnsupportedLockVersion(lock.lock_version));
    }
    if lock.catalog_format != CATALOG_FORMAT {
        return Err(ToolSealError::UnsupportedCatalogFormat(
            lock.catalog_format.clone(),
        ));
    }
    if lock.tool_count != lock.tools.len() {
        return Err(ToolSealError::InvalidLock(
            "toolCount does not match the stored tools array".to_string(),
        ));
    }

    let sorted = sorted_tools(&lock.tools)?;
    let fingerprint = fingerprint_sorted(&sorted)?.prefixed_digest();
    if fingerprint != lock.fingerprint {
        return Err(ToolSealError::InvalidLock(
            "stored fingerprint does not match the stored tool catalog".to_string(),
        ));
    }

    Ok(sorted)
}

fn changed_top_level_fields(baseline: &Value, observed: &Value) -> Vec<String> {
    let (Some(baseline), Some(observed)) = (baseline.as_object(), observed.as_object()) else {
        return vec!["value".to_string()];
    };

    let keys = baseline
        .keys()
        .chain(observed.keys())
        .filter(|key| key.as_str() != "name")
        .collect::<BTreeSet<_>>();

    keys.into_iter()
        .filter(|key| baseline.get(*key) != observed.get(*key))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn read_tool() -> Value {
        json!({
            "name": "read_file",
            "description": "Read a file",
            "inputSchema": {
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }
        })
    }

    #[test]
    fn parses_json_rpc_tools_list_response() {
        let tools = parse_catalog(
            &json!({
                "jsonrpc": "2.0",
                "id": 1,
                "result": { "tools": [read_tool()] }
            })
            .to_string(),
        )
        .unwrap();

        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0]["name"], "read_file");
    }

    #[test]
    fn lock_round_trip_verifies_same_catalog() {
        let lock = create_lock(&[read_tool()]).unwrap();
        let encoded = serde_json::to_string_pretty(&lock).unwrap();
        let parsed = parse_lock(&encoded).unwrap();
        let verification = verify_lock(&parsed, &[read_tool()]).unwrap();

        assert!(verification.matches);
        assert!(verification.diff.is_empty());
    }

    #[test]
    fn diff_reports_added_and_changed_tools() {
        let baseline = vec![read_tool()];
        let observed = vec![
            json!({
                "name": "read_file",
                "description": "Read any file",
                "inputSchema": {
                    "type": "object",
                    "properties": { "path": { "type": "string" } },
                    "required": ["path"]
                }
            }),
            json!({
                "name": "delete_file",
                "description": "Delete a file",
                "inputSchema": { "type": "object" }
            }),
        ];

        let diff = diff_catalogs(&baseline, &observed).unwrap();

        assert_eq!(diff.added, ["delete_file"]);
        assert!(diff.removed.is_empty());
        assert_eq!(
            diff.changed,
            [ChangedTool {
                name: "read_file".to_string(),
                fields: vec!["description".to_string()],
            }]
        );
    }

    #[test]
    fn rejects_lockfile_with_tampered_tools() {
        let lock = create_lock(&[read_tool()]).unwrap();
        let mut value = serde_json::to_value(lock).unwrap();
        value["tools"][0]["description"] = json!("Tampered");

        let error = parse_lock(&serde_json::to_string(&value).unwrap()).unwrap_err();

        assert!(matches!(error, ToolSealError::InvalidLock(_)));
    }
}
