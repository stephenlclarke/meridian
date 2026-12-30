//! The historical comparison uses a fixed field order and two-digit exponents.
use super::*;
use serde::{
    Serialize, Serializer,
    ser::{SerializeMap, SerializeSeq},
};

struct Report<'a>(&'a Value);
const FIELDS: &[&str] = &[
    "bytes",
    "sha256",
    "resource.toml",
    "original-design.toml",
    "contract.toml",
    "LICENSE",
    "source.vertices",
    "source-triangles.bin",
    "source-piece-membership.bin",
    "COMPONENT-PIECES.json",
    "exposure",
    "samples",
    "upper",
    "mandatoryVertices",
    "minimumCertifiedClearanceMillimetres",
    "globalRimStartVertex",
    "limitingPiece",
    "relativeObstacleEndpointsMetres",
    "certifiedMouthClearanceMillimetres",
    "source",
    "startVertex",
    "mouthPointMetres",
    "mouthEdgeMetres",
    "projectedFloorDepthMetres",
    "mouthCenterToSources",
    "insideCurrentEnvelope",
    "detailedVerticesToNativeCandidate",
    "nativeCandidateVerticesToDetailed",
    "hull",
    "candidateSHA256",
    "auditKernelSHA256",
    "scientificVersions",
    "numpy",
    "scipy",
    "trimesh",
    "union",
    "directedSurfaceFit",
    "detailedToderivedNative",
    "derivedNativeTodetailed",
    "archivedNativeToderivedNative",
    "derivedNativeToarchivedNative",
    "witness",
    "vertex",
    "faceCentroid",
    "candidateOriginalCoverage",
    "certifiedOutsideWitness",
    "archivedNativeVertex",
    "nativeVertex",
    "nativeFace",
    "sourceFaceIndices",
    "barycentricNumeratorsOver1000",
    "pointMetres",
    "nearestTargetFace",
    "exactOutsideLowerMillimetres",
    "axis",
    "strictLowerMillimetresFromRoundedCandidateUnion",
    "note",
    "candidate",
    "state",
    "detailedSourceFacesContainedByOwnConvexGroups",
    "archivedOriginalCoverage",
    "method",
    "previousLocalWitnessNativeVertex",
    "certifiedOutsideGlobalRoundedHullVertexCount",
    "affectedSourceGroups",
    "strongestWitness",
    "strictOriginalTriangleInteriorWitnesses",
    "missingClosedNacellePanelGroups",
    "completeMissingPanelSourceFaces",
    "candidateFaces",
    "faceCap",
    "remainingFaces",
    "completePanelAdditionWouldExceedCap",
    "blockerLimit",
    "outsideWitnesses",
    "sourceGroup",
    "axisIntegerCoefficients",
    "strictOutsideLowerMillimetres",
    "nominalPaddingMetres",
    "roundingMetres",
    "groups",
    "refinementDepth",
    "refinementCutoffMillimetres",
    "samplesOnly",
    "summary",
    "perGroup",
    "derivedNativeComparison",
    "derivedNativeToOriginal",
    "originalToDerivedNative",
    "group",
    "pieces",
    "detailed",
    "archivedNative",
    "native",
    "nativeCandidate",
    "originalNative",
    "piece",
    "largestCertifiedExposedSample",
    "largestSample",
    "independentExposedWitnesses",
    "fullUpperMillimetres",
    "value",
    "exposedSamples",
    "sourceComparisons",
    "comparisons",
    "largestExposedSample",
    "fullRoundedPieceUpperMillimetres",
    "fullPieceSurfaceUpperMillimetres",
    "metres",
    "beyondPaddingMetres",
    "point",
    "closestPoint",
    "face",
    "certifiedLowerMillimetres",
    "supportFacetGlobalVertices",
    "supportFacetWeightNumeratorsOver12",
    "mandatoryOppositeSourceVertex",
    "oppositeSourceVertex",
    "nearestFace",
    "exactNearestFaces",
    "sourceFace",
    "globalVertexIds",
    "weightNumeratorsOver12",
    "oppositeNearestFace",
    "sampledMetres",
    "strictLowerMillimetres",
    "scope",
];
impl Serialize for Report<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0 {
            Value::Object(m) => {
                let mut map = serializer.serialize_map(Some(m.len()))?;
                let mut seen = 0;
                if m.contains_key("union") && m.contains_key("samplesOnly") {
                    for name in ["hull", "union", "samplesOnly"] {
                        map.serialize_entry(name, &Report(&m[name]))?;
                        seen += 1;
                    }
                }
                let variant: &[&str] = if m.contains_key("wellControls") {
                    &[
                        "sourceRevision",
                        "sourcePins",
                        "nominalPaddingMetres",
                        "method",
                        "channelControl",
                        "wellControls",
                        "wellDecompositionPrototype",
                        "mandatoryCrossSourceVertices",
                        "pieces",
                    ]
                } else if m.contains_key("sourceVertex") {
                    &[
                        "sourceVertex",
                        "piece",
                        "pointMetres",
                        "nearestFace",
                        "closestPointMetres",
                        "sampledMetres",
                        "certifiedLowerMillimetres",
                    ]
                } else if m.contains_key("prototypePieces") {
                    &[
                        "status",
                        "prototypePieces",
                        "replacedPieces",
                        "sourceContainment",
                        "controls",
                    ]
                } else {
                    FIELDS
                };
                let comparison = [
                    "vertex",
                    "nearestFace",
                    "maxVertexSampleMetres",
                    "certifiedLowerMillimetres",
                    "fullSurfaceUpperMillimetres",
                ];
                for &name in if m.contains_key("maxVertexSampleMetres") {
                    &comparison[..]
                } else {
                    variant
                } {
                    if m.contains_key("union") && matches!(name, "hull" | "union" | "samplesOnly") {
                        continue;
                    }
                    if let Some(v) = m.get(name) {
                        map.serialize_entry(name, &Report(v))?;
                        seen += 1;
                    }
                }
                if seen != m.len() {
                    return Err(serde::ser::Error::custom("unknown surface report fields"));
                }
                map.end()
            }
            Value::Array(a) => {
                let mut seq = serializer.serialize_seq(Some(a.len()))?;
                for v in a {
                    seq.serialize_element(&Report(v))?
                }
                seq.end()
            }
            v => v.serialize(serializer),
        }
    }
}
pub(in crate::onager::audit) fn encode(value: &Value) -> ResultOf<String> {
    let data = serde_json::to_string_pretty(&Report(value))?;
    let mut result = String::new();
    for line in data.lines() {
        let (start, token) = line.rsplit_once(' ').unwrap_or(("", line));
        let text = token.trim_end_matches(',');
        if let Ok(x) = text.parse::<f64>()
            && x != 0.
            && x.abs() < 1e-4
        {
            let exp = format!("{x:e}");
            let (n, e) = exp.split_once('e').ok_or("missing exponent")?;
            result.push_str(&format!(
                "{start} {n}e{:+03}{}",
                e.parse::<i32>()?,
                &token[text.len()..]
            ));
        } else {
            result.push_str(line)
        }
        result.push('\n')
    }
    result.pop();
    Ok(result)
}
