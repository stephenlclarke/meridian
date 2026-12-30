use super::*;
pub(super) const FILE: &str = "NATIVE-CANDIDATE-STATUS.json";
const STATUS: &str = "IMPLEMENTED_SOURCE_GENERATOR_UNEXECUTED_NOT_NATIVE_QUALIFIED";
pub(super) fn validate(id: &str, p: &Value, files: &Outputs) -> Result<()> {
    if id == "SH022" && p["candidatePin"] != sha(&files[FILE]) {
        return Err("changed candidate receipt".into());
    }
    if id != "SH021" {
        return Ok(());
    }
    let proposal = parse(&files["native-candidate-blueprint.json"])?;
    let baseline = &proposal["baseline"];
    if proposal["ship"] != id
        || proposal["status"] != STATUS
        || proposal["r3ContractSHA256"] != sha(&files["contract.toml"])
        || proposal["originalSource"]["sha256"] != p["geometry"]
        || baseline["declaredNativeFaces"] != 744
        || baseline["limit"] != 512
        || baseline["installedResourceUnchanged"] != true
    {
        return Err("changed Zebra proposal".into());
    }
    for (key, name) in [
        ("currentResource", "resource.toml"),
        ("componentOwnership", "ownership.json"),
        ("recipe", "native-candidate-recipe.py"),
        ("tests", "native-candidate-tests.py"),
    ] {
        if proposal[key]["sha256"] != sha(&files[name]) {
            return Err("unbound proposal input".into());
        }
    }
    Ok(())
}
pub(super) fn append(key: &str, manifest: &mut Value, files: &Outputs) {
    if key == "sh021" {
        manifest["nativeAlternative"] = json!({"status":STATUS,"installedResourceUnchanged":true,"scope":"Separate original 20-part source generator proposal retained; not executed or selected by this port."});
    } else if key == "sh022" {
        let hash = pin(&files[FILE]);
        manifest["separateNativeCandidate"] = json!({"receipt":FILE,"bytes":hash["bytes"],"sha256":hash["sha256"],"status":"CACHED_INPUT_UNQUALIFIED_NOT_SELECTED"});
    }
}
pub(super) fn receipt(p: &Value, files: &Outputs) -> Result<Vec<u8>> {
    let inputs = provenance(files, &p["candidate"])?;
    let blueprint = parse(&files["peerBlueprint"])?;
    let qualification = parse(&files["qualificationInputs"])?;
    let peer = unique(&blueprint["entries"], "SH022")?;
    let row = unique(&qualification["rows"], "SH022")?;
    let pins = &p["pins"];
    if peer["r3ContractSHA256"] != row["r3SHA256"]
        || row["r3SHA256"] != pins["contract.toml"][1]
        || [peer, row].into_iter().any(|s| {
            s["originalSource"]["sha256"] != p["geometry"]
                || s["currentResource"]["sha256"] != pins["resource.toml"][1]
        })
        || peer["componentOwnership"]["sha256"] != pins["ownership.json"][1]
        || peer["declaredOriginalNativeFaces"] != 964
        || peer["originalComponents"] != 27
        || blueprint["limit"] != 512
        || qualification["limits"]["nativeTriangleLimit"] != 512
        || blueprint["status"] != STATUS
        || qualification["status"]
            != "INPUTS_FOR_G1_ONLY_NOT_FIDELITY_NATIVE_PHYSICAL_OR_RUNTIME_QUALIFICATION"
        || row["physicalRecord"]["sha256"] != pins["physical.json"][1]
        || row["blueprint"]["sha256"] != p["candidate"]["peerBlueprint"][1]
        || row["criteria"]["continuousFidelityStatus"]
            != "UNISSUED_GENERAL_METRIC_AND_TOLERANCE_NO_AUTOMATIC_PASS"
    {
        return Err("changed Peregrine candidate boundary".into());
    }
    document(json!({
        "schema":"meridian-original-candidate-status/1","hull":"SH022","legacyRevision":p["revision"],
        "parentInputs":inputs,
        "peerProposal":{"id":blueprint["id"],"status":blueprint["status"],"entryStatus":peer["status"],"reportedOriginalNativeFaces":peer["declaredOriginalNativeFaces"],"originalComponents":peer["originalComponents"],"exactFaceLimit":blueprint["limit"],"recipe":row["recipe"],"tests":row["tests"]},
        "laterQualificationInputs":{"status":qualification["status"],"sourceCommit":qualification["sourceCommit"],"actualRunHead":qualification["actualRunHead"],"actualRunSession":qualification["actualRunSession"],"cache":row["cache"],"sampledPartIndices":row["parts"]["sampledIndices"],"fixedPartIndices":row["parts"]["exactFixedIndices"],"continuousFidelityStatus":row["criteria"]["continuousFidelityStatus"],"adoptionRoute":row["adoptionRoute"],"candidateFaceCount":null},
        "scope":"The later record identifies a cached input; the candidate geometry bytes and actual count are not in this frozen Git tree. Neither proposal nor cached input was adopted or qualified here. Only the original 964-face packaged source is used."
    }))
}
