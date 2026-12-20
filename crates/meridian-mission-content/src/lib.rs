//! Frozen original authored mission bytes and identity checks.
//!
//! This crate supplies content to the mission controller. It parses no TOML, executes no Lua,
//! opens no files and grants no native mission capability, progress, payment or geometry.

use sha2::{Digest, Sha256};
use std::fmt;

mod generated;

pub use generated::{BUNDLED_PACKS, HISTORICAL_REFERENCE_PACKS};

pub const ORIGINAL_REVISION: &str = "a11fe16924d87d06021816f9037952afcbac08db";
pub const ORIGINAL_TREE: &str = "68fec574df12ddf74acb14747e0dd6839f478642";
pub const ORIGINAL_LICENSE: &str = include_str!("../notices/ORIGINAL-L337-MIT.txt");
pub const SOURCE_PROVENANCE: &str = include_str!("../SOURCE.json");

// These are the original installed-library and resource protocol limits, not machine limits.
pub const MAX_PACKS: usize = 128;
pub const MAX_SCRIPT_FILE_BYTES: usize = 262_144;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Sha256Digest(pub [u8; 32]);

impl Sha256Digest {
    pub fn of(bytes: &[u8]) -> Self {
        let hash = Sha256::digest(bytes);
        let mut result = [0; 32];
        result.copy_from_slice(hash.as_ref());
        Self(result)
    }
}

impl fmt::Display for Sha256Digest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(formatter, "{byte:02x}")?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Original,
    OriginalOptional,
    HistoricalReference,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DigestBasis {
    /// Original manifest, entry and any sorted declared Lua-module resources.
    TextResources,
    /// Exact Swift source pin; the controller must also supply original canonical model bytes.
    OriginalGeometryRequired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceKind {
    Manifest,
    LuaEntry,
    LuaModule,
    Model,
    /// Fixed original C01 records, loaded separately from ScriptPackLibrary in Swift.
    NativeProp,
    Documentation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resource<'a> {
    pub path: &'a str,
    pub bytes: &'a [u8],
    pub kind: ResourceKind,
    pub sha256: Sha256Digest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pack<'a> {
    pub folder: &'a str,
    pub namespace: &'a str,
    pub mission: &'a str,
    pub definition: &'a str,
    pub version: &'a str,
    pub schema_version: u8,
    pub mission_api: u8,
    pub legacy_minimum_engine: &'a str,
    pub priority: u16,
    pub entry_path: &'a str,
    pub scope: Scope,
    pub expected_legacy_digest: Sha256Digest,
    pub digest_basis: DigestBasis,
    pub digest_source: &'a str,
    pub capabilities: &'a [&'a str],
    pub geometry_references: &'a [&'a str],
    pub texture_references: &'a [&'a str],
    pub required_paths: &'a [&'a str],
    pub resources: &'a [Resource<'a>],
}

impl<'a> Pack<'a> {
    /// A path is a closed resource-map key, never an operating-system path.
    pub fn resource(&self, path: &str) -> Result<&'a Resource<'a>, ContentError> {
        if !canonical_resource_path(path) {
            return Err(ContentError::InvalidResourcePath);
        }
        self.resources
            .iter()
            .find(|resource| resource.path == path)
            .ok_or(ContentError::MissingResource)
    }

    pub fn manifest_bytes(&self) -> Result<&'a [u8], ContentError> {
        Ok(self.resource("manifest.toml")?.bytes)
    }

    pub fn entry_bytes(&self) -> Result<&'a [u8], ContentError> {
        Ok(self.resource(self.entry_path)?.bytes)
    }

    /// All entries require the corresponding native family to be wired by the host.
    /// Presence in the registry is deliberately not an executable-capability advertisement.
    pub fn required_native_family(&self) -> &'a str {
        self.definition
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentError {
    TooManyPacks,
    InvalidIdentity,
    InvalidVersion,
    UnsupportedFormat,
    InvalidDescriptor,
    DuplicatePack,
    InvalidResourcePath,
    DuplicateResource,
    MissingResource,
    UnsupportedBytes,
    ResourceTooLarge,
    DigestMismatch,
}

impl fmt::Display for ContentError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::TooManyPacks => "Original script library exceeds 128 pack versions",
            Self::InvalidIdentity => "Invalid original namespace, mission or definition identity",
            Self::InvalidVersion => "Mission version must have three canonical numeric components",
            Self::UnsupportedFormat => "Unsupported original manifest schema, API or engine format",
            Self::InvalidDescriptor => "Original content descriptor is inconsistent",
            Self::DuplicatePack => "Duplicate mission definition and version",
            Self::InvalidResourcePath => "Mission resources require canonical relative paths",
            Self::DuplicateResource => "Duplicate mission resource path",
            Self::MissingResource => "A required mission resource is missing",
            Self::UnsupportedBytes => {
                "Mission resources require UTF-8 text without NUL or Lua bytecode"
            }
            Self::ResourceTooLarge => "Mission resource exceeds its original loader byte limit",
            Self::DigestMismatch => "Mission resource bytes differ from their pinned SHA-256",
        };
        formatter.write_str(text)
    }
}

impl std::error::Error for ContentError {}

#[derive(Debug)]
pub struct Registry<'a> {
    packs: &'a [Pack<'a>],
}

impl<'a> Registry<'a> {
    /// Validate trusted content descriptors and bytes before exposing the closed library.
    /// Semantic manifest validation and legacy pack-digest reconstruction belong to the controller.
    pub fn new(packs: &'a [Pack<'a>]) -> Result<Self, ContentError> {
        if packs.len() > MAX_PACKS {
            return Err(ContentError::TooManyPacks);
        }
        for (index, pack) in packs.iter().enumerate() {
            validate_pack(pack)?;
            if packs[..index]
                .iter()
                .any(|other| other.definition == pack.definition && other.version == pack.version)
            {
                return Err(ContentError::DuplicatePack);
            }
        }
        Ok(Self { packs })
    }

    pub fn entries(&self) -> &'a [Pack<'a>] {
        self.packs
    }

    /// Namespaces may repeat. Definition plus version is the unambiguous content key.
    pub fn get(&self, definition: &str, version: &str) -> Option<&'a Pack<'a>> {
        self.packs
            .iter()
            .find(|pack| pack.definition == definition && pack.version == version)
    }
}

/// Canonical originals and the separately labelled original optional story.
/// Historical generated-courier content is retained only in HISTORICAL_REFERENCE_PACKS.
pub fn bundled() -> Result<Registry<'static>, ContentError> {
    Registry::new(BUNDLED_PACKS)
}

pub fn canonical_resource_path(path: &str) -> bool {
    let parts = path.split('/');
    let mut count = 0;
    for part in parts {
        count += 1;
        let bytes = part.as_bytes();
        if count > 8
            || bytes.is_empty()
            || bytes.len() > 80
            || !(bytes[0].is_ascii_alphanumeric() || bytes[0] == b'_' || bytes[0] == b'-')
            || !bytes
                .iter()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(*byte, b'_' | b'-' | b'.'))
        {
            return false;
        }
    }
    count > 0
}

fn identifier(value: &str) -> bool {
    let bytes = value.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 80
        && bytes[0].is_ascii_lowercase()
        && bytes.iter().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(*byte, b'.' | b'-')
        })
}

fn version(value: &str) -> bool {
    let mut parts = value.split('.');
    for _ in 0..3 {
        let Some(part) = parts.next() else {
            return false;
        };
        if part.is_empty()
            || !part.bytes().all(|byte| byte.is_ascii_digit())
            || (part.len() > 1 && part.starts_with('0'))
        {
            return false;
        }
    }
    parts.next().is_none()
}

fn resource_limit(resource: &Resource<'_>) -> Result<usize, ContentError> {
    if resource.kind != ResourceKind::NativeProp {
        return Ok(MAX_SCRIPT_FILE_BYTES);
    }
    // These fixed source-owned props use NativeC01Props/NativeC01ClinicCradle, not readFile.
    match resource.path {
        "native-props/maintenance-cradle.json" => Ok(1_048_576),
        "native-props/relay-node.json" | "native-props/timing-standard.json" => Ok(4_194_304),
        _ => Err(ContentError::InvalidDescriptor),
    }
}

fn validate_pack(pack: &Pack<'_>) -> Result<(), ContentError> {
    if !identifier(pack.namespace)
        || !identifier(pack.mission)
        || pack.definition.split_once('/') != Some((pack.namespace, pack.mission))
        || !canonical_resource_path(pack.folder)
        || pack.folder.contains('/')
    {
        return Err(ContentError::InvalidIdentity);
    }
    if !version(pack.version) {
        return Err(ContentError::InvalidVersion);
    }
    if pack.schema_version != 2 || pack.mission_api != 2 || pack.legacy_minimum_engine != "2.0.0" {
        return Err(ContentError::UnsupportedFormat);
    }
    if pack.priority > 1000
        || pack.capabilities.is_empty()
        || pack.capabilities.len() > 64
        || !pack.capabilities.contains(&"script-lua-v1")
        || pack.capabilities.iter().any(|value| !identifier(value))
        || pack
            .capabilities
            .iter()
            .enumerate()
            .any(|(index, value)| pack.capabilities[..index].contains(value))
        || !canonical_resource_path(pack.entry_path)
        || !pack.entry_path.ends_with(".lua")
        || pack.digest_source.is_empty()
    {
        return Err(ContentError::InvalidDescriptor);
    }
    let has_geometry = !pack.geometry_references.is_empty();
    if has_geometry != (pack.digest_basis == DigestBasis::OriginalGeometryRequired)
        || (!has_geometry && pack.resources.iter().any(|r| r.kind == ResourceKind::Model))
    {
        return Err(ContentError::InvalidDescriptor);
    }
    validate_pack_resources(pack)?;
    let manifest = pack.resource("manifest.toml")?;
    let entry = pack.resource(pack.entry_path)?;
    if manifest.kind != ResourceKind::Manifest
        || entry.kind != ResourceKind::LuaEntry
        || pack
            .resources
            .iter()
            .filter(|r| r.kind == ResourceKind::Manifest)
            .count()
            != 1
        || pack
            .resources
            .iter()
            .filter(|r| r.kind == ResourceKind::LuaEntry)
            .count()
            != 1
    {
        return Err(ContentError::InvalidDescriptor);
    }
    Ok(())
}

fn validate_pack_resources(pack: &Pack<'_>) -> Result<(), ContentError> {
    if pack.required_paths.len() != pack.resources.len() {
        return Err(ContentError::MissingResource);
    }
    for (index, path) in pack.required_paths.iter().enumerate() {
        if !canonical_resource_path(path) {
            return Err(ContentError::InvalidResourcePath);
        }
        if pack.required_paths[..index].contains(path) {
            return Err(ContentError::DuplicateResource);
        }
        pack.resource(path)?;
    }
    for (index, resource) in pack.resources.iter().enumerate() {
        if !canonical_resource_path(resource.path) {
            return Err(ContentError::InvalidResourcePath);
        }
        if pack.resources[..index]
            .iter()
            .any(|r| r.path == resource.path)
        {
            return Err(ContentError::DuplicateResource);
        }
        if resource.bytes.len() > resource_limit(resource)? {
            return Err(ContentError::ResourceTooLarge);
        }
        if std::str::from_utf8(resource.bytes).is_err()
            || resource.bytes.contains(&0)
            || (matches!(
                resource.kind,
                ResourceKind::LuaEntry | ResourceKind::LuaModule
            ) && resource.bytes.starts_with(b"\x1bLua"))
        {
            return Err(ContentError::UnsupportedBytes);
        }
        if Sha256Digest::of(resource.bytes) != resource.sha256 {
            return Err(ContentError::DigestMismatch);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
