use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{CATALOG_FORMAT, FingerprintError, fingerprint_tools, normalize_tools};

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
        Value::Object(object) => {
            if let Some(Value::Array(tools)) = object.get("tools") {
                tools.clone()
            } else if let Some(Value::Object(result)) = object.get("result") {
                match result.get("tools") {
                    Some(Value::Array(tools)) => tools.clone(),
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

    Ok(normalize_tools(&tools)?)
}

pub fn create_lock(tools: &[Value]) -> Result<ToolSealLock, ToolSealError> {
    let tools = normalize_tools(tools)?;
    let fingerprint = fingerprint_tools(&tools)?;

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
    validate_lock(lock)?;
    let observed_tools = normalize_tools(observed_tools)?;
    let observed = fingerprint_tools(&observed_tools)?.prefixed_digest();
    let diff = diff_catalogs(&lock.tools, &observed_tools)?;

    Ok(Verification {
        matches: lock.fingerprint == observed && diff.is_empty(),
        expected_fingerprint: lock.fingerprint.clone(),
        observed_fingerprint: observed,
        diff,
    })
}

pub fn diff_catalogs(
    baseline_tools: &[Value],
    observed_tools: &[Value],
) -> Result<CatalogDiff, ToolSealError> {
    let baseline = tools_by_name(&normalize_tools(baseline_tools)?)?;
    let observed = tools_by_name(&normalize_tools(observed_tools)?)?;

    let baseline_names = baseline.keys().cloned().collect::<BTreeSet<_>>();
    let observed_names = observed.keys().cloned().collect::<BTreeSet<_>>();

    let added = observed_names
        .difference(&baseline_names)
        .cloned()
        .collect::<Vec<_>>();
    let removed = baseline_names
        .difference(&observed_names)
        .cloned()
        .collect::<Vec<_>>();

    let mut changed = Vec::new();
    for name in baseline_names.intersection(&observed_names) {
        let baseline_tool = baseline
            .get(name)
            .expect("intersection key exists in baseline");
        let observed_tool = observed
            .get(name)
            .expect("intersection key exists in observed");
        if baseline_tool != observed_tool {
            changed.push(ChangedTool {
                name: name.clone(),
                fields: changed_top_level_fields(baseline_tool, observed_tool),
            });
        }
    }

    Ok(CatalogDiff {
        added,
        removed,
        changed,
    })
}

fn validate_lock(lock: &ToolSealLock) -> Result<(), ToolSealError> {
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

    let normalized = normalize_tools(&lock.tools)?;
    let fingerprint = fingerprint_tools(&normalized)?.prefixed_digest();
    if fingerprint != lock.fingerprint {
        return Err(ToolSealError::InvalidLock(
            "stored fingerprint does not match the stored tool catalog".to_string(),
        ));
    }

    Ok(())
}

fn tools_by_name(tools: &[Value]) -> Result<BTreeMap<String, Value>, ToolSealError> {
    let mut result = BTreeMap::new();
    for (index, tool) in tools.iter().enumerate() {
        let Some(name) = tool.get("name").and_then(Value::as_str) else {
            return Err(FingerprintError::MissingToolName { index }.into());
        };
        result.insert(name.to_string(), tool.clone());
    }
    Ok(result)
}

fn changed_top_level_fields(baseline: &Value, observed: &Value) -> Vec<String> {
    let (Some(baseline), Some(observed)) = (baseline.as_object(), observed.as_object()) else {
        return vec!["value".to_string()];
    };

    let keys = baseline
        .keys()
        .chain(observed.keys())
        .filter(|key| key.as_str() != "name")
        .cloned()
        .collect::<BTreeSet<_>>();

    keys.into_iter()
        .filter(|key| baseline.get(key) != observed.get(key))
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
