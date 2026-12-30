//! Local supports on the original detail and both native representations.
use super::*;
use crate::studio::definition::parse;
use prepare::{encode_line, pins};
use serde_json::json;
use std::{collections::BTreeSet, path::PathBuf};

mod cheetah;
mod collar;
mod collision;
mod fidelity;
pub(super) mod fit;
mod lanner;
mod rabbit;
mod recipe;
mod routes;
type Face = [usize; 3];
type Key = (String, usize);

struct Pack<'a> {
    key: &'a str,
    policy: &'a Value,
    base: PathBuf,
    dir: PathBuf,
    resource: Value,
    candidate: Value,
    owners: Value,
    finite: Value,
    streams: Outputs,
    scale: f64,
}

struct Assembly {
    partition: Option<[Value; 2]>,
    spans: Vec<Vec<usize>>,
    slots: Vec<Key>,
    groups: Vec<u8>,
    points: Vec<Point>,
    split: usize,
}

impl Assembly {
    fn add(&mut self, mesh: &Mesh, parts: &Value, recesses: bool) -> Result<()> {
        let mut occurrences = BTreeMap::new();
        let mut vertex = 0usize;
        let mut face = 0usize;
        let mut well: Option<Key> = None;
        for part in array(parts)? {
            let name = string(&part["name"])?;
            let end = vertex
                .checked_add(index(&part["vertexCount"])?)
                .ok_or("vertex overflow")?;
            let stop = face
                .checked_add(index(&part["faceCount"])?)
                .ok_or("face overflow")?;
            if part["faceStart"] != face
                || part["vertexStart"] != vertex
                || end > mesh.points.len()
                || stop > mesh.triangles.len()
                || mesh.triangles[face..stop]
                    .iter()
                    .flatten()
                    .any(|v| !(vertex..end).contains(v))
            {
                return Err("part boundaries changed".into());
            }
            let n = occurrences.entry(name).or_insert(0usize);
            *n += 1;
            let key = if recesses && name.contains("/recess-service-strut-") {
                let current = well.as_ref().ok_or("unbound strut")?;
                if name.rsplit_once('/').map(|x| x.0) != Some(current.0.as_str()) {
                    return Err("strut outside its well".into());
                }
                current.clone()
            } else {
                let k = (
                    name.to_string(),
                    if recesses {
                        part.get("originalOccurrence")
                            .map(index)
                            .transpose()?
                            .unwrap_or(*n)
                    } else {
                        *n
                    },
                );
                well = name.contains("/service-well-").then(|| k.clone());
                k
            };
            let slot = self
                .slots
                .iter()
                .position(|v| v == &key)
                .unwrap_or_else(|| {
                    self.slots.push(key);
                    self.slots.len() - 1
                });
            self.groups
                .extend(std::iter::repeat_n(u8::try_from(slot)?, end - vertex));
            vertex = end;
            face = stop;
        }
        if vertex != mesh.points.len() || face != mesh.triangles.len() {
            return Err("incomplete part inventory".into());
        }
        self.points.extend_from_slice(&mesh.points);
        Ok(())
    }
    fn members(&self, i: usize) -> Vec<usize> {
        if let Some(span) = self.spans.get(i) {
            return span.clone();
        }
        self.groups
            .iter()
            .enumerate()
            .filter_map(|(n, &v)| (usize::from(v) == i).then_some(n))
            .collect()
    }
}

impl<'a> Pack<'a> {
    fn new(key: &'a str, policy: &'a Value) -> Result<Self> {
        let base = root().join("assets/fleet").join(key);
        let dir = root().join("integration").join(string(&policy["folder"])?);
        let files = prepare::inputs(&base, &dir, policy)?;
        let frozen = read(
            &dir.join("FROZEN-SOURCES.json"),
            string(&policy["binding"]["FROZEN-SOURCES.json"])?,
        )?;
        if frozen["tree"] != policy["tree"] {
            return Err("changed frozen tree".into());
        }
        let recipe = &parse(include_bytes!("../../fleet.json"))?[key];
        let candidate_name = string(&policy["candidate"])?;
        let mut candidate = read(
            &base.join(candidate_name),
            string(&recipe["inputs"][candidate_name])?,
        )?;
        let mut resource = model(&files["resource.toml"])?;
        let contract = model(&files["contract.toml"])?;
        let archive = parse(&files["native-export.json"])?;
        let finite = if key == "sh061" {
            collar::engineering(&files)?
        } else {
            parse(&files["finite-dry-source.json"])?
        };
        let owners = read(
            &dir.join("ORIGINAL-OWNERSHIP.json"),
            string(&policy["binding"]["ORIGINAL-OWNERSHIP.json"])?,
        )?;
        let mut scale = prepare::scale(policy)?;
        let collision = policy.get("visibleVertices").is_some();
        if key != "sh066" && !collision && policy.get("changed").is_none() {
            let data = recipe::create(key, &resource, &owners, &archive["sourceSHA256"])?;
            let actual = fs::read(base.join(candidate_name))?;
            if data != actual {
                let pos = data
                    .iter()
                    .zip(&actual)
                    .position(|(x, y)| x != y)
                    .unwrap_or(0);
                return Err(format!(
                    "candidate differs at {pos}: {}",
                    String::from_utf8_lossy(&data[pos..][..80.min(data.len() - pos)])
                )
                .into());
            }
        }
        let status = if collision && candidate_name != "GENERATED-COLLISION.json" {
            "SOURCE_GEOMETRY_ONLY"
        } else if key == "sh066" || collision || policy.get("changed").is_some() {
            "GENERATED_CANDIDATE_ONLY_NOT_INSTALLED_OR_NATIVE_QUALIFIED"
        } else {
            "PROJECT_AUTHORED_ARTWORK_CANDIDATE"
        };
        if resource["nativeDesign"] != archive["nativeDesign"]
            || archive["sourceSHA256"] != candidate["originalSourceSHA256"]
            || num(&finite["metresPerSourceUnit"])? != scale
            || recipe["scale"] != policy["ratio"]
            || candidate["status"] != status
            || resource["catalogue"]["playerFlyable"] != (key == "sh061")
            || resource["catalogue"]["normalPurchaseEligible"] != (key == "sh061")
            || key != "sh066"
                && !collision
                && (contract["geometry"]["nativeFaceLimit"] != 512
                    || contract["access"]["playerFlyable"] != true
                    || contract["access"]["purchasePolicy"] != "blueprintFabrication")
        {
            return Err("changed native provenance, scale or access".into());
        }
        if collision {
            collision::normalise(key, policy, &mut resource, &mut candidate, scale)?;
            scale = 1.;
        }
        for (i, lod) in [
            &resource["design"],
            &resource["nativeDesign"],
            &candidate["nativeCandidate"],
        ]
        .into_iter()
        .enumerate()
        {
            if policy["faces"][i] != array(&lod["faces"])?.len() {
                return Err("changed face count".into());
            }
        }
        let streams = process(key, recipe)?;
        for (name, data) in &streams {
            if recipe["outputs"][name][1] != sha(data) {
                return Err(format!("stream mismatch {name}").into());
            }
        }
        Ok(Self {
            key,
            policy,
            base,
            dir,
            resource,
            candidate,
            owners,
            finite,
            streams,
            scale,
        })
    }
    fn file(&self, name: &str) -> Result<Value> {
        read(&self.dir.join(name), string(&self.policy["binding"][name])?)
    }
    fn assembly(&self, reduced: bool) -> Result<Assembly> {
        let d = Mesh::new(&self.resource["design"], self.scale)?;
        let models = &self.owners["models"];
        let (source, parts) = if reduced {
            (&self.candidate["nativeCandidate"], &self.candidate["parts"])
        } else {
            (
                &self.resource["nativeDesign"],
                &models["nativeDesign"]["parts"],
            )
        };
        let low = Mesh::new(source, self.scale)?;
        let mut a = Assembly {
            partition: None,
            spans: vec![],
            slots: vec![],
            groups: vec![],
            points: vec![],
            split: d.points.len(),
        };
        if self.key == "sh048" {
            lanner::split(&mut a, self, reduced, &d, &low, parts)?;
            return Ok(a);
        }
        let recesses = self.policy.get("changed").is_none();
        a.add(&d, &models["design"]["parts"], recesses)?;
        a.add(&low, parts, recesses)?;
        if self.policy["groups"] != a.slots.len()
            || reduced && self.policy["vertices"] != json!([d.points.len(), low.points.len()])
        {
            return Err("changed grouped shape".into());
        }
        Ok(a)
    }
    fn path(&self, name: &str) -> PathBuf {
        if name.ends_with("-STUDIO.json") {
            self.dir.join(name)
        } else {
            self.base.join(name)
        }
    }
    fn build(&self) -> Result<Outputs> {
        let a = self.assembly(true)?;
        let id = self.key.to_uppercase();
        let ratio = &self.policy["ratio"];
        let faces = &self.policy["faces"];
        let base = &self.resource["design"];
        let mesh = |m: &Value, g: &[u8]| json!({"vertices":m["vertices"],"triangles":m["faces"],"groups":g});
        let (materials, textures) = prepare::appearance(base)?;
        let dry = &self.finite["emptyDryReference"];
        let inertia = array(&dry["inertiaAboutCentreOfMassKgM2"])?
            .as_chunks::<3>()
            .0;
        if array(&dry["inertiaAboutCentreOfMassKgM2"])?.len() != 9 {
            return Err("invalid tensor".into());
        }
        let mut items = vec![];
        let pieces = a
            .slots
            .iter()
            .map(|(name, n)| json!({"name":name,"occurrence":n}))
            .collect::<Vec<_>>();
        let table = encode_line(&json!({"pieces":pieces,"roundingMetres":0.02}))?;
        for n in [
            "source.vertices",
            "source-triangles.bin",
            "source-piece-membership.bin",
            "PIECES.json",
            "visual.bin",
            "archive-native-visual.bin",
            "candidate-native-visual.bin",
        ] {
            let n = match n {
                "archive-native-visual.bin" if self.collision() => "native-visual.bin",
                "candidate-native-visual.bin" if self.collision() => continue,
                _ => n,
            };
            let data = match n {
                "source-piece-membership.bin" => a.groups.clone(),
                "PIECES.json" => table.clone(),
                _ => self.streams[n].clone(),
            };
            items.push((n.to_string(), data));
        }
        let report = |name: &str, mut row: Value| -> Result<Value> {
            let bytes = fs::read(self.base.join(name))?;
            row["bytes"] = json!(bytes.len());
            row["sha256"] = json!(sha(&bytes));
            Ok(row)
        };
        let file = string(&self.policy["candidate"])?;
        let mut low = json!({"artifact":file,"faces":faces[2],"faceLimit":512});
        if file.contains("project-") {
            low["recipeOrigin"] = json!("project-authored")
        }
        let probes = if self.key == "sh061" {
            rabbit::pieces(self, &mut items)?;
            collar::probes(self)?
        } else if self.key == "sh066" {
            rabbit::pieces(self, &mut items)?;
            rabbit::probes(self)?
        } else {
            prepare::probes(&self.file("candidate-support.json")?["routes"])?
        };
        if probes.len()
            != match self.key {
                "sh066" => 4,
                "sh061" => 3,
                _ => 7,
            }
        {
            return Err("changed route count".into());
        }
        let mut package = json!({
        "schema":1,"id":id,"name":self.resource["name"],"metresPerUnit":self.scale,
        "roundingMetres":0.02,"detail":mesh(base,&a.groups[..a.split]),"native":mesh(&self.candidate["nativeCandidate"],&a.groups[a.split..]),
        "materials":materials,"faceMaterials":base["faceMaterials"],"faceTextures":textures,
        "engineering":{"massKg":dry["massKg"],"centerOfMass":dry["centreMetres"],"inertia":inertia},
        "flight":{"maxSpeed":self.resource["game"]["speed"]},"clearances":probes,
        "provenance":{"sourceId":id,"revision":self.policy["revision"],"frozenResource":report("resource.toml",json!({}))?,
        "frozenNativeArchive":report("native-export.json",json!({"artifact":"native-export.json","faces":faces[1]}))?,
        "separateNativeCandidate":report(file,low)?,"derivedHashes":pins(&items),"originalScaleRatio":ratio,
        "engineeringReference":dry["id"],"scope":"offline catalogue art inspection"}});
        if let Some([detail, native]) = a.partition {
            package["detail"] = detail;
            package["native"] = native;
        }
        if self.key == "sh066" {
            return rabbit::package(items, package);
        }
        if self.collision() {
            return self.inspection(items, package, a.slots.len());
        }
        items.push((
            string(&self.policy["studio"])?.to_string(),
            encode_line(&package)?,
        ));
        let manifest = if self.key == "sh061" {
            json!({"id":id,"originalScaleRatio":ratio,"archivedDetailFaces":faces[0],"archivedNativeFaces":faces[1],"candidateNativeFaces":faces[2],"candidateNativeFaceLimit":512,"artworkGroups":a.slots.len(),"collisionGroups":72,"outputs":pins(&items)})
        } else {
            json!({"id":id,"metresPerUnit":self.scale,"sourceScaleRatio":ratio,"archivedDetailFaces":faces[0],"archivedNativeFaces":faces[1],"candidateNativeFaces":faces[2],"candidateNativeFaceLimit":512,"supportGroups":a.slots.len(),"outputs":pins(&items)})
        };
        items.push(("SOURCE-GEOMETRY.json".into(), encode_line(&manifest)?));
        Ok(items.into_iter().collect())
    }
    fn check(&self, write: bool) -> Result<()> {
        let outputs = self.build()?;
        for name in outputs.keys() {
            prepare::validate_path(&self.path(name))?
        }
        for (name, data) in outputs {
            let path = self.path(&name);
            if write {
                prepare::replace(&path, &data)?
            }
            let old = fs::read(&path)?;
            if data != old {
                let offset = old.iter().zip(&data).position(|(x, y)| x != y);
                return Err(format!("changed {name} at {offset:?}").into());
            }
        }
        Ok(())
    }
}
fn profiles() -> Result<Value> {
    parse(include_bytes!("art/profiles.json"))
}
pub fn run(args: &[String]) -> Result<()> {
    if args.first().is_some_and(|k| k == "sh082") {
        return cheetah::run(&args[1..]);
    }
    let [key, mode] = args else {
        return Err("expected art shNNN --check | --write | contacts | archive-fit | candidate-fit | candidate-fidelity".into());
    };
    let list = profiles()?;
    if matches!(mode.as_str(), "--check-candidate" | "--rebuild-candidate") {
        return restore(
            key,
            list.get(key).ok_or("unknown project")?,
            mode == "--rebuild-candidate",
        );
    }
    let pack = Pack::new(key, list.get(key).ok_or("unknown artwork")?)?;
    match mode.as_str() {
        "--check" | "--write" => pack.check(mode == "--write"),
        "contacts" => {
            use std::io::Write;
            std::io::stdout().write_all(&encode_line(&routes::report(&pack)?)?)?;
            Ok(())
        }
        "archive-routes" | "candidate-routes" => {
            println!(
                "{}",
                serde_json::to_string_pretty(&rabbit::generate(
                    &pack,
                    mode == "candidate-routes"
                )?)?
            );
            Ok(())
        }
        "archive-fit" | "candidate-fit" => {
            println!(
                "{}",
                serde_json::to_string_pretty(&fit::report(&pack, mode == "candidate-fit")?)?
            );
            Ok(())
        }
        "candidate-fidelity" => {
            println!(
                "{}",
                serde_json::to_string_pretty(&fidelity::report(&pack)?)?
            );
            Ok(())
        }
        _ => Err("unknown report".into()),
    }
}

fn restore(key: &str, p: &Value, write: bool) -> Result<()> {
    let dir = root().join("integration").join(string(&p["folder"])?);
    let base = root().join("assets/fleet").join(key);
    let files = prepare::inputs(&base, &dir, p)?;
    let resource = model(&files["resource.toml"])?;
    let archive = parse(&files["native-export.json"])?;
    if resource["id"] != key.to_ascii_uppercase()
        || resource["nativeDesign"] != archive["nativeDesign"]
    {
        return Err("wrong archive".into());
    }
    let owners = read(
        &dir.join("ORIGINAL-OWNERSHIP.json"),
        string(&p["binding"]["ORIGINAL-OWNERSHIP.json"])?,
    )?;
    let data = recipe::create(key, &resource, &owners, &archive["sourceSHA256"])?;
    let name = string(&p["candidate"])?;
    let digest = &parse(include_bytes!("../../fleet.json"))?[key]["inputs"][name];
    if *digest != sha(&data) {
        return Err("candidate digest mismatch".into());
    }
    let path = base.join(name);
    prepare::validate_path(&path)?;
    if write {
        prepare::replace(&path, &data)?
    }
    if fs::read(path)? != data {
        return Err("candidate mismatch".into());
    }
    Ok(())
}
#[cfg(test)]
mod tests;
