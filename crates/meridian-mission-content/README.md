# Original mission content

This crate owns frozen original content bytes and typed identity/resource lookup. It has no dependency on the mission controller or World, no filesystem/window/GPU/clock access and no Lua execution. The controller consumes its raw manifest and closed path-to-byte map, parses the original manifest, computes the original legacy digest and verifies the native host bindings before executing a callback. Validate the registry once when the host constructs its immutable content library; `get` and resource lookup do not rehash the bundle.

Compiler, Rust tests and Clippy are **UNRUN** in this author packet. Root owns the serial workspace/lock join, G2 the whole-source review, G1 Mac execution and the existing Dell owners Linux/native Windows execution. Source freezing and formatting do not establish compiler, controller or native-game acceptance.

## Exact inputs and eligibility

[SOURCE.json](SOURCE.json) binds every imported path, Git blob, byte count and SHA-256 to original L337 revision `a11fe16924d87d06021816f9037952afcbac08db`, tree `68fec574df12ddf74acb14747e0dd6839f478642`. All 95 tracked ScriptPacks files are preserved byte for byte. The [original MIT notice](notices/ORIGINAL-L337-MIT.txt) is the exact source root license.

The normal registry contains 41 canonical original content/provider packs and one separately labelled project-authored optional story, The Guiding Light. The old `project.generated-couriers/courier` project adaptation is retained only in `HISTORICAL_REFERENCE_PACKS`; it does not replace original G02. These are content/provider counts, not counts of playable missions or a claim that all 64 missions have been ported. No new story, reward, callback, mission ID or trial is synthesized.

Manifest/Lua/JSON prose, callbacks, declarations and original version `1.0.0` remain exact. Original format fields `schemaVersion = 2`, `missionAPI = 2` and `minimumEngine = "2.0.0"` describe the legacy content protocol; they do not assert that the Rust product version is 2.0 or that every capability exists. Imported pack README links retain their original historical paths and text rather than rewriting frozen source.

Every entry exposes `required_native_family()` as its exact definition ID. This crate advertises **no executable native mission support**. The host must separately bind the original acceptance, custody, flight, combat, station, supplier, passenger, repair, deadline, payment, clue and save authorities. This also applies to journal-only opening scripts whose later work remains native. T01 is MC1's initial controller integration fixture; G02 is an optional parity fixture. Their existing typed World implementations remain the source of gameplay authority.

## Controller access

```rust
let library = meridian_mission_content::bundled()?;
let pack = library
    .get("l337.training/flight-reception", "1.0.0")
    .ok_or("Original T01 content is unavailable")?;
let manifest = pack.manifest_bytes()?;
let lua = pack.entry_bytes()?;
let resource = pack.resource("scripts/main.lua")?;
assert_eq!(lua, resource.bytes);
```

This sketch belongs inside a fallible host function. No filesystem resolver is necessary. Pack namespace alone is not unique: `l337.contract` and `l337.training` contain several missions. Registry keys use the exact `namespace/mission` definition plus explicit version. Multiple retained versions may coexist, while a duplicate definition/version refuses. Descriptor metadata is a trusted compiled index; it is not a replacement for the controller parsing and comparing the raw manifest's identity/version and computed digest. External downloaded content must use MC1's semantic loader, not invented trusted descriptors.

Registry validation checks descriptor format, canonical identifiers/version/path grammar, duplicate keys/resources, complete required membership, source-loader size limits, UTF-8, NUL/Lua-bytecode refusal and each real SHA-256. It returns typed errors and never mutates the source catalogue. Paths are closed map keys; absolute paths, drive/UNC paths, backslashes, dot components, empty components, escapes and undeclared resources refuse.

## Legacy digest and physical assets

The original `ScriptPackLibrary.read` hashes ScriptWire frames for `manifest.toml`, the exact entry path, sorted additional Lua module resources, then sorted model references with canonical `ShipDesign` JSON bytes. The registry retains 31 exact text-resource digests and 12 exact Swift geometry-dependent source pins. The Rust tests independently reproduce text-only golden framing. MC1 owns the executable loader/digest implementation.

`DigestBasis::OriginalGeometryRequired` is explicit. A raw model file hash is not its canonical design hash. Catalogue references need the current calibrated/scoped original hull provider, and asset references need the original canonical JSON representation. `geometry_references` and `texture_references` name unresolved provider inputs; their presence grants no hull, bitmap, native actor or capability. No Elite/Oolite/predecessor mesh, bitmap, Lua or campaign is imported.

The three original C01 `native-props` records are separate fixed native assets, excluded from the legacy ScriptPack digest. Their original loaders permit 4 MiB for relay/standard and 1 MiB for the cradle; ordinary script/model files retain the 256 KiB limit. The 1,974,970-byte relay and 1,061,221-byte timing standard must not be forced through `ScriptPackLibrary.readFile` or substituted with simpler geometry. All prop/asset bytes and original project MIT provenance remain unchanged. Their runtime geometry, textures, collision and structural semantics still belong to the native/fleet owners.

## Dependency and notices

The direct dependency is exact `sha2 = "=0.11.0"`, with default features disabled. The [workspace dependency catalogue](../meridian-missions/notices/shared-lock/RESOLVED-DEPENDENCIES.json) records its registry checksum, licences and transitive closure. The [earlier 0.11.1 receipt](notices/sha2-0.11.1/SOURCE.json) remains part of the source history.

New Rust code follows the workspace license; frozen originals and third-party terms keep their separate notices. Preserve the existing source-author-file absence, attribution and upstream Apple SDK policy where they apply to the application. Source/notice retention is not blanket legal or commercial acceptance.

## Reproduction and execution binding

Run `cargo run --locked --manifest-path tools/xtask/Cargo.toml -- mission freeze /path/to/the/immutable/a11fe169/checkout` from the workspace root. Append `--check` to compare all files without writing. The importer reads immutable Git blobs and refuses the human `~/github/elite` checkout. It regenerates only this crate's frozen packs, typed generated registry and source receipt. It must never be pointed at a live player profile or used to rewrite source scripts. The per-file source receipt remains byte-stable after formatting generated Rust metadata.

Root's exact integration delta is one workspace member, `crates/meridian-mission-content`; the crate manifest supplies its one pinned direct dependency. Root owns the corresponding Cargo.lock resolution and MC1's path dependency. This branch deliberately changes neither shared file. After that serial join and independent review, the platform owners run the normal locked workspace check/tests/strict Clippy and documentation/formatting gates. They must bind results to the actual joined SHA/tree and preserve raw failures. Native T01 acceptance remains separate from content and loader tests.

The tests cover all frozen entries and historical separation; independent SHA-256 and T01/G02 source/digest anchors; shared namespace versus duplicate definition/version; retained-version lookup; unsupported version/schema/API; path escape and undeclared paths; removed manifest/entry/native prop; duplicate resources and role substitution; corruption with unchanged pins; UTF-8/NUL/Lua bytecode even after repinning; original size/library bounds; original native-prop distinction; geometry-dependent digest refusal; all 31 text digest golden vectors; and presentable typed errors. The actual execution result is still UNRUN until those owners run them.
