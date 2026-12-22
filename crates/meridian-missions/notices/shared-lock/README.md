# Exact shared-lock dependency notices

This catalogue binds the joined Lua mission runtime to the exact shared Cargo resolution. [RESOLVED-DEPENDENCIES.json](RESOLVED-DEPENDENCIES.json) covers all 312 lock entries, with 305 third-party packages and seven workspace members. All 303 registry archive identities match their lock checksums. The two retained path dependencies match the original registry archive checksums recorded in [VENDOR.json](../../VENDOR.json), with local changes classified separately.

The original [52-package catalogue](../DEPENDENCIES.json) and its 100 notice texts remain unchanged as historical evidence. The current catalogue binds the projected integration lock. The original catalogue remains available for historical comparisons.

[REACHABILITY.json](REACHABILITY.json) records static dependency reachability from Cargo metadata filtered for each native target. It follows normal and build edges and excludes development edges.

| Native profile | Runtime and content | Desktop |
| --- | ---: | ---: |
| aarch64-apple-darwin | 54 | 166 |
| x86_64-unknown-linux-gnu | 54 | 179 |
| x86_64-pc-windows-msvc | 56 | 152 |

Counts include workspace packages. The combined lists contain 56 runtime and content packages and 234 desktop packages. They describe dependency reachability. A linked-library inventory must come from the build.

## Licence evidence and retained limits

Full texts come from the exact checksum-bound registry archive or its recorded upstream Git revision. Source evidence identifies archive members, hashes, authors and published licence identifiers. Upstream Markdown legal files are stored as `.md.txt` with identical bytes and their original paths recorded, so document formatting does not rewrite third-party terms.

The selected Lua 5.5.1 header contains the full 1994–2026 Lua notice. It is retained with the Rust wrapper licence and other bundled Lua headers. The root wrapper licence alone has an older Lua attribution. The `vendored` feature activates both Rust Lua source-builder dependencies, but the selected `lua55` build-script branch chooses `lua_src::Lua55`. The Rust LuaJIT builder is a build dependency; that does not establish selection or linkage of the LuaJIT C virtual machine. Its nested copyright file is preserved conservatively.

The mlua-sys, dasp_sample and four new Objective-C audio archives omit standalone licence files. The catalogue binds their retained terms to the Git revisions recorded by the published crates.

The dispatch and hexf-parse archives and recorded source trees do not contain standalone author licence texts. Their exact published authors and MIT or CC0-1.0 identifiers are retained. Canonical terms are supplied with their source evidence. The MIT template keeps its placeholders; no copyright year, upstream notice or new grant has been invented. The inherited CC0 issuer-text acquisition receipt and its historical candidate status are preserved, rather than silently recast as a raw HTTP file hash or new approval.

Exact upstream Apple SDK derivation caveats are retained for relevant Objective-C bindings. A crate licence identifier does not settle those caveats. This packet establishes source and notice bindings for owner review; it does not grant commercial, SDK, release or legal approval.

## Maintained patch and quality scope

[VENDOR-CLASSIFICATION.json](VENDOR-CLASSIFICATION.json) compares every retained vendor file with the original registry archives. It identifies 85 byte-identical upstream files, six maintained patched files and one upstream licence recovered from the pinned monorepo. Four patched files contain Rust source: `mlua/src/lib.rs`, `mlua/src/memory.rs`, `mlua/src/state/raw.rs` and `mlua/src/state.rs`. Both changed Cargo manifests are also maintained configuration.

The four patched Rust files remain in product source review, testing, coverage and static-analysis scope. A blanket vendor-directory exclusion would hide maintained allocator and state changes. Any future policy for byte-identical third-party files must use the explicit classification and preserve the complete patched files in scope. This audit changes no Sonar setting, gate, exclusion or suppression.

Before qualification, the execution owner must inspect the actual LCOV and analysis results for the patched paths and exercise the allocation observer, allocation failures, resize accounting, free-without-refund behavior, fixed VM initialisation and deterministic seed. Runtime and quality results are recorded separately against the examined commit.

## Primary references

Cargo's [metadata format](https://doc.rust-lang.org/cargo/commands/cargo-metadata.html), [feature rules](https://doc.rust-lang.org/cargo/reference/features.html) and [target/build dependency rules](https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html) define the fields used for static reachability. Archive and exact upstream licence URLs are recorded per package in the catalogue.

The [cargo-llvm-cov 0.9.1 documentation](https://github.com/taiki-e/cargo-llvm-cov/blob/v0.9.1/README.md) describes default report filtering. Its [report implementation](https://github.com/taiki-e/cargo-llvm-cov/blob/v0.9.1/src/report.rs) filters configured Cargo source directories and registry paths. The dependency-only coverage mode has registry-specific filtering, so it must not be assumed to retain these local path dependencies. Actual measured results remain necessary.

[Sonar's analysis-scope rules](https://docs.sonarsource.com/sonarqube-cloud/managing-your-projects/project-analysis/setting-analysis-scope/excluding-files-based-on-patterns) give exclusions precedence over overlapping inclusions. A blanket vendor exclusion cannot be repaired by adding overlapping inclusions for the four maintained files.
