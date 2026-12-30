//! SH038 retains two immutable inputs. The original drawings set both
//! distance targets. Only the derived proxy participates in the new union.
use super::*;
#[derive(Deserialize)]
struct Level {
    vertices: Vec<V>,
    triangles: Vec<[usize; 3]>,
    groups: Vec<usize>,
}
#[derive(Deserialize)]
struct Drawing {
    detail: Level,
    native: Level,
}
impl Level {
    fn faces(&self) -> Vec<Face> {
        self.triangles
            .iter()
            .map(|t| t.map(|i| self.vertices[i]))
            .collect()
    }
    fn scale(&mut self) -> ResultOf<()> {
        for p in &mut self.vertices {
            for v in p {
                *v *= 6000. / 611.;
            }
        }
        if self.groups.len() != self.vertices.len()
            || self
                .triangles
                .iter()
                .flatten()
                .any(|&i| i >= self.vertices.len())
        {
            return Err("invalid drawing".into());
        }
        Ok(())
    }
}
fn load_drawing(p: &Plan, name: &str) -> ResultOf<Drawing> {
    let bytes = fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../integration")
            .join(&p.folder)
            .join(name),
    )?;
    check(&bytes, &p.inputs[name])?;
    let mut model: Drawing = serde_json::from_slice(&bytes)?;
    model.detail.scale()?;
    model.native.scale()?;
    Ok(model)
}
fn compare(a: &Level, b: &Level, p: &Plan, i: usize) -> ResultOf<Value> {
    let faces = b.faces();
    let index = measure::index(&faces);
    let (vertex, face, _, d) = farthest(&index, &faces, &a.vertices, p.opposite[i])?;
    let lower = ((d * 1000.) as i64 - 1).max(0);
    if lower > 0 {
        let tris = faces.iter().map(|f| f.map(exact)).collect::<Vec<_>>();
        surface::verify_lower(&exact(a.vertices[vertex]), scale(), lower.into(), &tris)?;
    }
    let limit = 100 * ((d * 10.).ceil() as i64 + 2);
    let high = upper::replay(
        &index,
        &faces,
        limit,
        &a.faces(),
        p.facets.get(&(2 * p.count + i)).map_or(&[], Vec::as_slice),
        6,
    );
    Ok(
        json!({"vertex":vertex,"nearestFace":face,"maxVertexSampleMetres":d,"certifiedLowerMillimetres":lower,"fullSurfaceUpperMillimetres":high}),
    )
}
const CANDIDATE: &str = "DERIVED-NATIVE-CANDIDATE.json";
pub(super) fn audit() -> ResultOf<Value> {
    let p: Plan = serde_json::from_str(include_str!("copper/plan.json"))?;
    let original = load_drawing(&p, "ORIGINAL-ARCHIVE-CANDIDATE.json")?;
    let next = load_drawing(&p, CANDIDATE)?;
    let mut cloud = original.detail.vertices.clone();
    let split = cloud.len();
    cloud.extend_from_slice(&original.native.vertices);
    let mut faces = original.detail.triangles.clone();
    faces.extend(
        original
            .native
            .triangles
            .iter()
            .map(|f| f.map(|i| i + split)),
    );
    let mut members = vec![vec![]; p.count];
    let mut ids = BTreeMap::new();
    let key = |v: V| v.map(|x| if x == 0. { 0 } else { x.to_bits() });
    for (i, &v) in cloud.iter().enumerate() {
        ids.entry(key(v)).or_insert(i);
    }
    for level in [&next.detail, &next.native] {
        for (&v, &k) in level.vertices.iter().zip(&level.groups) {
            members
                .get_mut(k)
                .ok_or("unknown support")?
                .push(*ids.get(&key(v)).ok_or("invented point")?);
        }
    }
    let labels = (0..501)
        .flat_map(|part| {
            (0..if (2..=4).contains(&part) { 8 } else { 1 })
                .map(move |sector| format!("part-{part:03}-{sector}"))
        })
        .collect::<Vec<_>>();
    let s = Source {
        revision: Value::Null,
        cloud,
        faces,
        groups: members,
        labels,
    };
    let fans = include_bytes!("copper/fans.json");
    check(fans, &p.topology)?;
    let pieces = s.rebuild(fans, p.count)?;
    let fit = measure::fit("sh038", &p, &s, &pieces, false)?;
    let mut rows = vec![];
    for row in fit["pieces"].as_array().ok_or("missing pieces")? {
        let mut item = json!({"group":row["piece"],"comparisons":{}});
        for k in ["detailed", "native"] {
            let proof = &row["sourceComparisons"][k];
            item["comparisons"][k] = json!({"largestExposedSample":proof["largestExposedSample"],"fullRoundedPieceUpperMillimetres":proof["fullPieceSurfaceUpperMillimetres"]});
        }
        rows.push(item);
    }
    let mut comparison = json!({});
    for (i, (k, l)) in [("detailed", &original.detail), ("native", &original.native)]
        .into_iter()
        .enumerate()
    {
        comparison[k] = json!({"derivedNativeToOriginal":compare(&next.native,l,&p,2*i)?,"originalToDerivedNative":compare(l,&next.native,&p,2*i+1)?,
        "scope":"Independent bidirectional full surface bounds; shared patch kernel includes conservative extra 20 mm margin"});
    }
    // Preserve the provenance of the reference report, including the
    // original kernel digest. These values do not enter any calculation.
    Ok(
        json!({"hull":"SH038","candidateSHA256":p.inputs[CANDIDATE],"auditKernelSHA256":"5407ef1e5fad41810aa95444ca1338fe33a91e5c9857dcb752b4e4cf2fca6d0b",
    "scientificVersions":{"numpy":"2.5.5","scipy":"1.18.1","trimesh":"5.2.1"},"summary":fit["summary"],"perGroup":rows,
    "derivedNativeComparison":comparison,"scope":"Conservative full rounded piece upper bound covers exposed union; certified exposed sample lower. Derived native comparisons separate."}),
    )
}
