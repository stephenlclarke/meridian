use super::*;

fn original(definition: &str) -> Result<&'static Pack<'static>, ContentError> {
    bundled()?
        .get(definition, "1.0.0")
        .ok_or(ContentError::MissingResource)
}

fn replace_entry<'a>(pack: Pack<'a>, bytes: &'a [u8], repin: bool) -> Vec<Resource<'a>> {
    pack.resources
        .iter()
        .map(|resource| {
            if resource.kind == ResourceKind::LuaEntry {
                Resource {
                    bytes,
                    sha256: if repin {
                        Sha256Digest::of(bytes)
                    } else {
                        resource.sha256
                    },
                    ..*resource
                }
            } else {
                *resource
            }
        })
        .collect()
}

fn refuses(pack: Pack<'_>, reason: ContentError) {
    assert_eq!(
        Registry::new(std::slice::from_ref(&pack)).err(),
        Some(reason)
    );
}

#[test]
fn entire_original_bundle_and_separate_historical_reference_validate() -> Result<(), ContentError> {
    let registry = bundled()?;
    assert_eq!(registry.entries().len(), 42);
    assert_eq!(
        registry
            .entries()
            .iter()
            .filter(|p| p.scope == Scope::Original)
            .count(),
        41
    );
    assert_eq!(
        registry
            .entries()
            .iter()
            .filter(|p| p.scope == Scope::OriginalOptional)
            .count(),
        1
    );
    assert_eq!(
        registry
            .entries()
            .iter()
            .map(|p| p.resources.len())
            .sum::<usize>(),
        93
    );
    assert!(
        registry
            .get("project.generated-couriers/courier", "1.0.0")
            .is_none()
    );
    assert_eq!(HISTORICAL_REFERENCE_PACKS.len(), 1);
    Registry::new(HISTORICAL_REFERENCE_PACKS)?;
    assert_eq!(
        HISTORICAL_REFERENCE_PACKS[0].scope,
        Scope::HistoricalReference
    );
    Ok(())
}

#[test]
fn sha256_matches_independent_standard_vectors_including_leading_zeroes() {
    assert_eq!(
        Sha256Digest::of(b"").to_string(),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        Sha256Digest::of(b"abc").to_string(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        Sha256Digest::of(b"hello world").to_string(),
        "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9"
    );
    assert_eq!(Sha256Digest([0; 32]).to_string(), "0".repeat(64));
}

#[test]
fn t01_frozen_bytes_and_digest_are_exact_source_fixtures() -> Result<(), ContentError> {
    let pack = original("l337.training/flight-reception")?;
    assert_eq!(
        pack.expected_legacy_digest.to_string(),
        "bc01834e04f87816c8021b76fabe3d9b8f3af394ff8fcd420c4b7c3acf1350d4"
    );
    assert_eq!(
        Sha256Digest::of(pack.manifest_bytes()?).to_string(),
        "1c26539b4f08a5a876850b90e719575c07d26391206e9873378db994162911d8"
    );
    assert_eq!(
        Sha256Digest::of(pack.entry_bytes()?).to_string(),
        "5c5c6ff45bf1c41dfd12d987e0d64d1ac5ed90731e3487798b8590f0c4c2ff5a"
    );
    assert_eq!(
        pack.entry_bytes()?,
        include_bytes!("../packs/l337-flight-reception/scripts/main.lua")
    );
    assert_eq!(
        pack.required_native_family(),
        "l337.training/flight-reception"
    );
    assert_eq!(pack.digest_basis, DigestBasis::TextResources);
    Ok(())
}

#[test]
fn consented_freight_is_the_original_finite_supply_not_the_old_generated_courier()
-> Result<(), ContentError> {
    let pack = original("l337.contract/consented-freight")?;
    assert_eq!(
        pack.expected_legacy_digest.to_string(),
        "37ca73ed1b3f3656c42baedaf8dbaa3ee8aa3798ccf23e376c3c25ceac9bd572"
    );
    assert_eq!(
        Sha256Digest::of(pack.manifest_bytes()?).to_string(),
        "8bb5f739bf3c4658d6709b20149c8adcce0e1f32a3c7a67da39c35db8d8a46d4"
    );
    assert_eq!(
        Sha256Digest::of(pack.entry_bytes()?).to_string(),
        "2eb7865a6990e7a4badcdc20d7ff83f09967a8f50222697b91ed0e8cb61b1c22"
    );
    assert_ne!(
        pack.expected_legacy_digest,
        HISTORICAL_REFERENCE_PACKS[0].expected_legacy_digest
    );
    assert_eq!(pack.scope, Scope::Original);
    Ok(())
}

#[test]
fn shared_namespace_is_valid_but_duplicate_definition_version_is_refused()
-> Result<(), ContentError> {
    let first = *original("l337.training/flight-reception")?;
    let second = *original("l337.training/safe-gunnery")?;
    let packs = [first, second];
    let registry = Registry::new(&packs)?;
    assert!(registry.get(first.definition, first.version).is_some());
    assert!(registry.get(second.definition, second.version).is_some());
    let duplicate = [first, first];
    assert_eq!(
        Registry::new(&duplicate).err(),
        Some(ContentError::DuplicatePack)
    );
    Ok(())
}

#[test]
fn retained_versions_require_explicit_lookup_and_cannot_substitute() -> Result<(), ContentError> {
    let first = *original("l337.training/flight-reception")?;
    let second = Pack {
        version: "1.0.1",
        ..first
    };
    let packs = [first, second];
    let registry = Registry::new(&packs)?;
    assert_eq!(
        registry.get(first.definition, "1.0.0").map(|p| p.version),
        Some("1.0.0")
    );
    assert_eq!(
        registry.get(first.definition, "1.0.1").map(|p| p.version),
        Some("1.0.1")
    );
    assert!(registry.get(first.definition, "1.0.2").is_none());
    // A descriptor version is an index key only; the controller must parse and compare the manifest.
    Ok(())
}

#[test]
fn unsupported_schema_api_engine_and_noncanonical_versions_refuse() -> Result<(), ContentError> {
    let pack = *original("l337.training/flight-reception")?;
    for version in ["1.0", "01.0.0", "1.00.0", "1.0.0-beta", "1.0.0\n", ""] {
        refuses(Pack { version, ..pack }, ContentError::InvalidVersion);
    }
    refuses(
        Pack {
            schema_version: 3,
            ..pack
        },
        ContentError::UnsupportedFormat,
    );
    refuses(
        Pack {
            mission_api: 1,
            ..pack
        },
        ContentError::UnsupportedFormat,
    );
    refuses(
        Pack {
            legacy_minimum_engine: "3.0.0",
            ..pack
        },
        ContentError::UnsupportedFormat,
    );
    refuses(
        Pack {
            namespace: "l337.other",
            ..pack
        },
        ContentError::InvalidIdentity,
    );
    refuses(
        Pack {
            definition: "l337.training/flight-reception/escape",
            ..pack
        },
        ContentError::InvalidIdentity,
    );
    Ok(())
}

#[test]
fn path_escape_absolute_platform_paths_and_ambiguous_components_refuse() -> Result<(), ContentError>
{
    let pack = original("l337.training/flight-reception")?;
    for path in [
        "",
        "/scripts/main.lua",
        "../main.lua",
        "scripts/../main.lua",
        "scripts//main.lua",
        "./manifest.toml",
        "scripts/",
        "C:/main.lua",
        "C:\\main.lua",
        "\\\\host\\main.lua",
        "scripts/%2e%2e/main.lua",
        "scripts/main.lua\0",
        "scripts/ma\u{00ef}n.lua",
    ] {
        assert!(!canonical_resource_path(path), "{path:?}");
        assert_eq!(
            pack.resource(path).err(),
            Some(ContentError::InvalidResourcePath)
        );
    }
    assert!(!canonical_resource_path("a/b/c/d/e/f/g/h/i.lua"));
    assert!(!canonical_resource_path(&"a".repeat(81)));
    assert!(canonical_resource_path("scripts/main.lua"));
    assert!(canonical_resource_path("models/enclosure.json"));
    Ok(())
}

#[test]
fn missing_entry_manifest_native_prop_and_undeclared_path_refuse() -> Result<(), ContentError> {
    let t01 = *original("l337.training/flight-reception")?;
    for missing in ["manifest.toml", "scripts/main.lua"] {
        let resources: Vec<_> = t01
            .resources
            .iter()
            .copied()
            .filter(|r| r.path != missing)
            .collect();
        refuses(
            Pack {
                resources: &resources,
                ..t01
            },
            ContentError::MissingResource,
        );
    }
    assert_eq!(
        t01.resource("scripts/undeclared.lua").err(),
        Some(ContentError::MissingResource)
    );
    let glass = *original("l337.glass-meridian/glass-meridian")?;
    let resources: Vec<_> = glass
        .resources
        .iter()
        .copied()
        .filter(|r| r.path != "native-props/relay-node.json")
        .collect();
    refuses(
        Pack {
            resources: &resources,
            ..glass
        },
        ContentError::MissingResource,
    );
    Ok(())
}

#[test]
fn duplicate_resource_and_role_substitution_are_refused() -> Result<(), ContentError> {
    let pack = *original("l337.training/flight-reception")?;
    let resources = [pack.resources[0], pack.resources[0]];
    let paths = ["manifest.toml", "manifest.toml"];
    refuses(
        Pack {
            resources: &resources,
            required_paths: &paths,
            ..pack
        },
        ContentError::DuplicateResource,
    );
    let mut resources = pack.resources.to_vec();
    for resource in &mut resources {
        if resource.kind == ResourceKind::LuaEntry {
            resource.kind = ResourceKind::Documentation;
        }
    }
    refuses(
        Pack {
            resources: &resources,
            ..pack
        },
        ContentError::InvalidDescriptor,
    );
    Ok(())
}

#[test]
fn changed_lua_hash_refuses_and_does_not_replace_the_valid_library() -> Result<(), ContentError> {
    let pack = *original("l337.training/flight-reception")?;
    let baseline = bundled()?;
    let mut bytes = pack.entry_bytes()?.to_vec();
    bytes.push(b' ');
    let resources = replace_entry(pack, &bytes, false);
    refuses(
        Pack {
            resources: &resources,
            ..pack
        },
        ContentError::DigestMismatch,
    );
    assert_eq!(baseline.get(pack.definition, pack.version), Some(&pack));
    assert_eq!(
        original(pack.definition)?.entry_bytes()?,
        pack.entry_bytes()?
    );
    Ok(())
}

#[test]
fn invalid_utf8_nul_and_lua_bytecode_refuse_even_with_matching_raw_hashes()
-> Result<(), ContentError> {
    let pack = *original("l337.training/flight-reception")?;
    for bytes in [
        b"return {}\0".as_slice(),
        b"\xffreturn {}".as_slice(),
        b"\x1bLua-not-text".as_slice(),
    ] {
        let resources = replace_entry(pack, bytes, true);
        refuses(
            Pack {
                resources: &resources,
                ..pack
            },
            ContentError::UnsupportedBytes,
        );
    }
    Ok(())
}

#[test]
fn original_file_and_library_bounds_are_enforced() -> Result<(), ContentError> {
    let pack = *original("l337.training/flight-reception")?;
    let bytes = vec![b' '; MAX_SCRIPT_FILE_BYTES + 1];
    let resources = replace_entry(pack, &bytes, true);
    refuses(
        Pack {
            resources: &resources,
            ..pack
        },
        ContentError::ResourceTooLarge,
    );
    let packs = vec![pack; MAX_PACKS + 1];
    assert_eq!(
        Registry::new(&packs).err(),
        Some(ContentError::TooManyPacks)
    );
    Ok(())
}

#[test]
fn original_native_props_keep_their_distinct_limits_and_geometry_dependency()
-> Result<(), ContentError> {
    let glass = original("l337.glass-meridian/glass-meridian")?;
    assert_eq!(glass.digest_basis, DigestBasis::OriginalGeometryRequired);
    assert_eq!(
        glass.expected_legacy_digest.to_string(),
        "97d4ab6a0c65290dea7cd20b34f9e2a5c8d71911ad23255f907dd23e4941dd75"
    );
    let relay = glass.resource("native-props/relay-node.json")?;
    let standard = glass.resource("native-props/timing-standard.json")?;
    assert_eq!(relay.bytes.len(), 1_974_970);
    assert_eq!(standard.bytes.len(), 1_061_221);
    assert_eq!(resource_limit(relay)?, 4_194_304);
    assert_eq!(
        resource_limit(glass.resource("native-props/maintenance-cradle.json")?)?,
        1_048_576
    );
    assert_eq!(glass.geometry_references, ["catalogue:SH040"]);
    assert!(!glass.texture_references.is_empty());
    Ok(())
}

#[test]
fn geometry_dependent_pack_cannot_be_relabelled_as_text_only() -> Result<(), ContentError> {
    let glass = *original("l337.glass-meridian/glass-meridian")?;
    refuses(
        Pack {
            digest_basis: DigestBasis::TextResources,
            ..glass
        },
        ContentError::InvalidDescriptor,
    );
    assert_eq!(
        BUNDLED_PACKS
            .iter()
            .filter(|p| p.digest_basis == DigestBasis::OriginalGeometryRequired)
            .count(),
        12
    );
    assert!(
        BUNDLED_PACKS
            .iter()
            .all(|pack| pack.required_native_family() == pack.definition)
    );
    Ok(())
}

// Independent reproduction of the original two-value ScriptWire framing, used only as a
// golden content test. The actual manifest loader/legacy-digest implementation belongs to MC1.
fn text_digest(pack: &Pack<'_>) -> Result<Sha256Digest, ContentError> {
    let mut ordered = vec![
        pack.resource("manifest.toml")?,
        pack.resource(pack.entry_path)?,
    ];
    let mut modules: Vec<_> = pack
        .resources
        .iter()
        .filter(|r| r.kind == ResourceKind::LuaModule)
        .collect();
    modules.sort_by_key(|r| r.path);
    ordered.extend(modules);
    let mut hash = Sha256::new();
    for resource in ordered {
        let length =
            u32::try_from(resource.path.len()).map_err(|_| ContentError::InvalidResourcePath)?;
        let size =
            i64::try_from(resource.bytes.len()).map_err(|_| ContentError::ResourceTooLarge)?;
        hash.update([5]);
        hash.update(length.to_le_bytes());
        hash.update(resource.path.as_bytes());
        hash.update([3]);
        hash.update(size.to_le_bytes());
        hash.update(resource.bytes);
    }
    let mut result = [0; 32];
    result.copy_from_slice(hash.finalize().as_ref());
    Ok(Sha256Digest(result))
}

#[test]
fn every_text_resource_legacy_pin_matches_exact_original_wire_framing() -> Result<(), ContentError>
{
    let mut checked = 0;
    for pack in BUNDLED_PACKS.iter().chain(HISTORICAL_REFERENCE_PACKS) {
        if pack.digest_basis == DigestBasis::TextResources {
            assert_eq!(
                text_digest(pack)?,
                pack.expected_legacy_digest,
                "{}",
                pack.definition
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 31);
    Ok(())
}

#[test]
fn invalid_capability_descriptors_and_unknown_native_prop_loaders_refuse()
-> Result<(), ContentError> {
    let pack = *original("l337.training/flight-reception")?;
    refuses(
        Pack {
            capabilities: &[],
            ..pack
        },
        ContentError::InvalidDescriptor,
    );
    refuses(
        Pack {
            capabilities: &["story-v2"],
            ..pack
        },
        ContentError::InvalidDescriptor,
    );
    refuses(
        Pack {
            capabilities: &["script-lua-v1", "Script-Lua-v1"],
            ..pack
        },
        ContentError::InvalidDescriptor,
    );
    refuses(
        Pack {
            capabilities: &["script-lua-v1", "script-lua-v1"],
            ..pack
        },
        ContentError::InvalidDescriptor,
    );
    refuses(
        Pack {
            priority: 1001,
            ..pack
        },
        ContentError::InvalidDescriptor,
    );
    refuses(
        Pack {
            entry_path: "scripts/main.bin",
            ..pack
        },
        ContentError::InvalidDescriptor,
    );
    let unknown = Resource {
        path: "native-props/unknown.json",
        bytes: b"{}",
        kind: ResourceKind::NativeProp,
        sha256: Sha256Digest::of(b"{}"),
    };
    assert_eq!(
        resource_limit(&unknown),
        Err(ContentError::InvalidDescriptor)
    );
    Ok(())
}

#[test]
fn diagnostics_are_distinct_and_presentable_for_each_refusal() {
    let errors = [
        ContentError::TooManyPacks,
        ContentError::InvalidIdentity,
        ContentError::InvalidVersion,
        ContentError::UnsupportedFormat,
        ContentError::InvalidDescriptor,
        ContentError::DuplicatePack,
        ContentError::InvalidResourcePath,
        ContentError::DuplicateResource,
        ContentError::MissingResource,
        ContentError::UnsupportedBytes,
        ContentError::ResourceTooLarge,
        ContentError::DigestMismatch,
    ];
    let messages: Vec<_> = errors.iter().map(ToString::to_string).collect();
    for (index, message) in messages.iter().enumerate() {
        assert!(!message.is_empty());
        assert!(!messages[..index].contains(message));
    }
}
