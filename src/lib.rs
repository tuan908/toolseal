mod product;

pub use product::{
    CatalogDiff, ChangedTool, LOCKFILE_VERSION, PreparedLock, ToolSealError, ToolSealLock,
    Verification, create_lock, create_lock_owned, diff_catalogs, parse_catalog, parse_lock,
    verify_lock,
};

use std::{
    fmt,
    io::{self, Write},
};

use serde::{
    Serialize, Serializer,
    ser::{SerializeMap, SerializeSeq},
};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const CATALOG_FORMAT: &str = "toolseal/catalog/v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CatalogFingerprint {
    pub format: &'static str,
    pub algorithm: &'static str,
    pub digest: String,
    pub tool_count: usize,
}

impl CatalogFingerprint {
    pub fn prefixed_digest(&self) -> String {
        format!("{}:{}", self.algorithm, self.digest)
    }
}

#[derive(Debug)]
pub enum FingerprintError {
    Serialization(serde_json::Error),
    MissingToolName { index: usize },
    DuplicateToolName { name: String },
}

impl fmt::Display for FingerprintError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Serialization(error) => {
                write!(formatter, "unable to serialize tool catalog: {error}")
            }
            Self::MissingToolName { index } => {
                write!(formatter, "tool at index {index} is missing a string name")
            }
            Self::DuplicateToolName { name } => write!(formatter, "duplicate tool name: {name}"),
        }
    }
}

impl std::error::Error for FingerprintError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Serialization(error) => Some(error),
            Self::MissingToolName { .. } | Self::DuplicateToolName { .. } => None,
        }
    }
}

impl From<serde_json::Error> for FingerprintError {
    fn from(error: serde_json::Error) -> Self {
        Self::Serialization(error)
    }
}

pub fn fingerprint_tools<T: Serialize>(
    tools: &[T],
) -> Result<CatalogFingerprint, FingerprintError> {
    let mut values = Vec::with_capacity(tools.len());
    for (index, tool) in tools.iter().enumerate() {
        let value = serde_json::to_value(tool)?;
        tool_name(&value, index)?;
        values.push(value);
    }
    fingerprint_values(&values)
}

/// Fingerprint already parsed tools without copying their JSON trees.
pub fn fingerprint_values(tools: &[Value]) -> Result<CatalogFingerprint, FingerprintError> {
    let named = sorted_tools(tools)?;
    fingerprint_sorted(&named)
}

pub(crate) type NamedTool<'a> = (&'a str, &'a Value);

fn tool_name(tool: &Value, index: usize) -> Result<&str, FingerprintError> {
    tool.get("name")
        .and_then(Value::as_str)
        .ok_or(FingerprintError::MissingToolName { index })
}

pub(crate) fn sorted_tools(tools: &[Value]) -> Result<Vec<NamedTool<'_>>, FingerprintError> {
    let mut named = Vec::with_capacity(tools.len());
    for (index, tool) in tools.iter().enumerate() {
        named.push((tool_name(tool, index)?, tool));
    }
    named.sort_unstable_by(|a, b| a.0.cmp(b.0));
    reject_duplicates(named.iter().map(|(name, _)| *name))?;
    Ok(named)
}

fn reject_duplicates<'a>(names: impl Iterator<Item = &'a str>) -> Result<(), FingerprintError> {
    let mut previous = None;
    for name in names {
        if previous == Some(name) {
            return Err(FingerprintError::DuplicateToolName {
                name: name.to_owned(),
            });
        }
        previous = Some(name);
    }
    Ok(())
}

pub(crate) fn normalize_tools(mut tools: Vec<Value>) -> Result<Vec<Value>, FingerprintError> {
    for (index, value) in tools.iter().enumerate() {
        tool_name(value, index)?;
    }
    tools.sort_unstable_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    reject_duplicates(tools.iter().filter_map(|v| v["name"].as_str()))?;
    for value in &mut tools {
        value.sort_all_objects();
    }
    Ok(tools)
}

pub(crate) fn fingerprint_sorted(
    tools: &[NamedTool<'_>],
) -> Result<CatalogFingerprint, FingerprintError> {
    #[derive(Serialize)]
    struct Envelope<'a> {
        // Field order is part of the v1 wire representation.
        format: &'static str,
        tools: ToolSequence<'a>,
    }
    let mut writer = io::BufWriter::with_capacity(16 * 1024, HashWriter(Sha256::new()));
    serde_json::to_writer(
        &mut writer,
        &Envelope {
            format: CATALOG_FORMAT,
            tools: ToolSequence(tools),
        },
    )?;
    writer.flush().map_err(serde_json::Error::io)?;
    let (hash, _) = writer.into_parts();
    let digest = format!("{:x}", hash.0.finalize());
    Ok(CatalogFingerprint {
        format: CATALOG_FORMAT,
        algorithm: "sha256",
        digest,
        tool_count: tools.len(),
    })
}

struct HashWriter(Sha256);

impl Write for HashWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.update(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct ToolSequence<'a>(&'a [NamedTool<'a>]);

impl Serialize for ToolSequence<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.0.len()))?;
        for (_, value) in self.0 {
            seq.serialize_element(&Canonical(value))?;
        }
        seq.end()
    }
}

struct Canonical<'a>(&'a Value);

impl Serialize for Canonical<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0 {
            Value::Object(object) => {
                let mut map = serializer.serialize_map(Some(object.len()))?;
                // Default serde_json maps already iterate in sorted order.
                // A dependent crate can enable preserve_order via Cargo feature unification.
                if object.keys().is_sorted() {
                    for (key, val) in object {
                        map.serialize_entry(key, &Canonical(val))?;
                    }
                } else {
                    let mut entries: Vec<_> = object.iter().collect();
                    entries.sort_unstable_by(|a, b| a.0.cmp(b.0));
                    for (key, val) in entries {
                        map.serialize_entry(key, &Canonical(val))?;
                    }
                }
                map.end()
            }
            Value::Array(values) => {
                let mut seq = serializer.serialize_seq(Some(values.len()))?;
                for value in values {
                    seq.serialize_element(&Canonical(value))?;
                }
                seq.end()
            }
            value => value.serialize(serializer),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn read_tool() -> Value {
        json!({
            "name": "read_file",
            "description": "Read a file",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" }
                },
                "required": ["path"]
            }
        })
    }

    #[test]
    fn fingerprint_is_independent_of_tool_order() {
        let read = read_tool();
        let search = json!({
            "name": "search",
            "description": "Search files",
            "inputSchema": { "type": "object" }
        });

        let forward = fingerprint_tools(&[read.clone(), search.clone()]).unwrap();
        let reversed = fingerprint_tools(&[search, read]).unwrap();

        assert_eq!(forward, reversed);
    }

    #[test]
    fn fingerprint_changes_when_declared_capabilities_change() {
        let original = fingerprint_tools(&[read_tool()]).unwrap();
        let changed = fingerprint_tools(&[json!({
            "name": "read_file",
            "description": "Read any file",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" }
                },
                "required": ["path"]
            }
        })])
        .unwrap();

        assert_ne!(original.digest, changed.digest);
    }

    #[test]
    fn fixed_v1_test_vector_is_stable() {
        let fingerprint = fingerprint_tools(&[read_tool()]).unwrap();

        assert_eq!(
            fingerprint.prefixed_digest(),
            "sha256:a7f8050ac787d46fef79505e907fc6aa06fbaf3394de75afa409144c06ac8b8f"
        );
    }

    #[test]
    fn duplicate_tool_names_are_rejected() {
        let error = fingerprint_tools(&[read_tool(), read_tool()]).unwrap_err();

        assert!(matches!(
            error,
            FingerprintError::DuplicateToolName { name } if name == "read_file"
        ));
    }
}
