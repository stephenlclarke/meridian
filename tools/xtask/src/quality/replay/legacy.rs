//! The first rounded hulls predate the common byteReplay contract. Keep their
//! certified bounds separate from the later byte-exact contact and fit commands.
use super::*;

pub(super) fn extend(work: &mut Work, files: &Hashes) -> Result<()> {
    work.entry("sh008".into()).or_default().push(Job::new(
        "sh008-goshawk",
        "SURFACE-FIT.json",
        "measure --air {id}",
        "7f936de1e79b7275fd72d99ac277604b8027bae25797199fce1f42bc158e6043",
    )?);
    for (folder, digest) in [
        (
            "sh036-zebu",
            "d0e964668ec684e954d2b82cbdb2fb606e5c3be4871417dd579908ba60b841d3",
        ),
        (
            "sh041-serval-fighter",
            "6dd7f939415e49854b57e806c82287c498ad625a3bcde7ceba45b4f5d35af920",
        ),
    ] {
        work.entry(folder[..5].into()).or_default().push(Job::new(
            folder,
            "STATION-RESULT.json",
            "xtask early {id} --station",
            digest,
        )?);
    }
    work.entry("sh171".into()).or_default().push(Job::new(
        "sh171-medusa",
        "SHIELD-FIT.json",
        "xtask early {id} --shield",
        "9f55b973022f4ef3e39d0cd714f82e4fce60577f8e5e60793d91cbb35b87c715",
    )?);
    let folder = "sh038-vulture-mk2";
    let file = "SURFACE-FIT.json";
    let hash = files
        .get(&format!("integration/{folder}/{file}"))
        .ok_or("missing Vulture II fit")?;
    if hash != "159a2c15e59e9cf3790f74fd7ab00967d93bbe761719c9e80ef97fff03d33ded" {
        return Err("changed SH038 fit".into());
    }
    work.entry("sh038".into()).or_default().push(Job::new(
        folder,
        file,
        "measure --air {id}",
        hash,
    )?);
    let folder = "sh039-vulture-mk3";
    let raw = parse(&fs::read(
        root()
            .join("integration")
            .join(folder)
            .join("CRITERIA.json"),
    )?)?;
    for (path, h) in raw["rawFiles"]
        .as_object()
        .ok_or("missing Vulture evidence")?
    {
        let digest = match files.get(path) {
            Some(v) => v.clone(),
            None => sha(&fs::read(evidence::within(&root(), path)?)?),
        };
        if digest != string(h)? {
            return Err(format!("changed Vulture source {path}").into());
        }
    }
    for (suffix, mode) in [
        ("DIRECTED-FIT", ""),
        ("ORIGINAL-ENVELOPE-FIT", " --union original"),
        ("CANDIDATE-ENVELOPE-FIT", " --union candidate"),
        ("COVERAGE-GAP", " --coverage-gap"),
        ("SHIELD-BLOCKER", " --shield"),
    ] {
        let file = format!("{suffix}.json");
        let job = Job::new(
            folder,
            &file,
            &format!("measure --audit {{id}}{mode}"),
            string(&raw["rawFiles"][format!("integration/{folder}/{file}")])?,
        )?;
        work.entry("sh039".to_owned()).or_default().push(job);
    }
    work.entry("sh039".to_owned()).or_default().push(Job::new(
        folder,
        "STATION-RESULT.json",
        "xtask early {id} --station",
        string(&raw["rawFiles"][format!("integration/{folder}/STATION-RESULT.json")])?,
    )?);
    let audit = parse(include_bytes!(
        "../../../../../crates/meridian-geometry/src/bin/hull-measure/onager/audit/profiles.json"
    ))?;
    // These regenerated certificates have different witnesses from the archived
    // reports. Preserve both pins and check the bounds independently.
    let mut measured: BTreeMap<String, String> =
        serde_json::from_slice(include_bytes!("measured.json"))?;
    for (id, spec) in audit.as_object().ok_or("no audit profiles")? {
        let mut job = Job::new(
            string(&spec["folder"])?,
            "SURFACE-FIT.json",
            "measure --audit {id}",
            string(&spec["receipt"])?,
        )?;
        if files.get(&format!("integration/{}", job.name)) != Some(&job.digest) {
            return Err("changed audit reference".into());
        }
        job.measured = Some(measured.remove(id).ok_or("missing measured audit pin")?);
        work.entry(id.clone()).or_default().push(job);
    }
    if !measured.is_empty() {
        return Err("unexpected audit output pin".into());
    }
    let air = parse(include_bytes!(
        "../../../../../crates/meridian-geometry/src/bin/hull-measure/onager/air/profiles.json"
    ))?;
    for (id, spec) in air.as_object().ok_or("missing fit profiles")? {
        if id == "sh033" {
            continue;
        }
        let folder = string(&spec["folder"])?;
        if matches!(
            id.as_str(),
            "sh012" | "sh013" | "sh014" | "sh016" | "sh018" | "sh020" | "sh023" | "sh037"
        ) {
            let name = "CONTACT-RESULT.json";
            let digest = files
                .get(&format!("integration/{folder}/{name}"))
                .ok_or("missing early contact result")?;
            work.entry(id.clone()).or_default().push(Job::new(
                folder,
                name,
                "xtask aperture {id}",
                digest,
            )?);
        }
        let prefix = match id.as_str() {
            "sh009" => "SH009-",
            "sh037" => "DETERMINISTIC-",
            _ => "",
        };
        for (suffix, mode) in [
            ("SURFACE-FIT", ""),
            ("ORIGINAL-DIFFERENCE", " --difference"),
        ] {
            if id.as_str() < "sh012" && !mode.is_empty() {
                continue;
            }
            let file = format!("{prefix}{suffix}.json");
            let sha = files
                .get(&format!("integration/{folder}/{file}"))
                .ok_or_else(|| format!("missing original {folder}/{file}"))?;
            let job = Job::new(folder, &file, &format!("measure --air {{id}}{mode}"), sha)?;
            work.entry(id.clone()).or_default().push(job);
        }
    }
    Ok(())
}

pub(super) fn audit(actual: &[u8], expected: &[u8]) -> Result<()> {
    let a = parse(actual)?;
    let b = parse(expected)?;
    for field in ["hull", "manifestSha256", "legacyRevision", "pieceCount"] {
        if a[field].is_null() || a[field] != b[field] {
            return Err(format!("recomputed audit changed {field}").into());
        }
    }
    let rows = array(&a["perPiece"])?;
    if rows.is_empty()
        || !rows
            .iter()
            .map(|v| &v["piece"])
            .eq(array(&b["perPiece"])?.iter().map(|v| &v["piece"]))
    {
        return Err("audit piece inventory changed".into());
    }
    for domain in ["detailed", "nativeCandidate"] {
        let measured = &a["sourceComparisons"][domain];
        let reference = &b["sourceComparisons"][domain];
        let upper = |v: &Value| index(&v["certifiedUpperMillimetres"]);
        let lower = |v: &Value| index(&v["largestExposedSample"]["certifiedLowerMillimetres"]);
        let max = rows
            .iter()
            .map(|r| index(&r["comparisons"][domain]["fullRoundedPieceUpperMillimetres"]))
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .max();
        if upper(measured)? > upper(reference)?
            || lower(measured)? < lower(reference)?
            || Some(upper(measured)?) != max
        {
            return Err(format!("weaker {domain} surface certificate").into());
        }
    }
    Ok(())
}
