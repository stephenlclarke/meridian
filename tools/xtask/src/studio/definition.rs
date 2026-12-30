use crate::{vectors::face, *};
use serde::{
    Deserialize, Deserializer,
    de::{Error, MapAccess, SeqAccess, Visitor},
};
use serde_json::{Map, json};
use std::{collections::HashMap, fmt, fs};

// Reject duplicate fields at any depth, including user-supplied provenance.
struct Unique(Value);
impl<'de> Deserialize<'de> for Unique {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct Fields;
        impl<'de> Visitor<'de> for Fields {
            type Value = Unique;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("unambiguous JSON")
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Unique, A::Error> {
                let mut obj = Map::new();
                while let Some(k) = map.next_key::<String>()? {
                    if obj.contains_key(&k) {
                        return Err(A::Error::custom(format!("duplicate field {k}")));
                    }
                    obj.insert(k, map.next_value::<Unique>()?.0);
                }
                Ok(Unique(Value::Object(obj)))
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Unique, A::Error> {
                let mut a = Vec::new();
                while let Some(v) = seq.next_element::<Unique>()? {
                    a.push(v.0)
                }
                Ok(Unique(Value::Array(a)))
            }
            fn visit_bool<E>(self, v: bool) -> std::result::Result<Unique, E> {
                Ok(Unique(v.into()))
            }
            fn visit_unit<E>(self) -> std::result::Result<Unique, E> {
                Ok(Unique(Value::Null))
            }
            fn visit_str<E>(self, v: &str) -> std::result::Result<Unique, E> {
                Ok(Unique(v.into()))
            }
            fn visit_u64<E>(self, v: u64) -> std::result::Result<Unique, E> {
                Ok(Unique(v.into()))
            }
            fn visit_i64<E>(self, v: i64) -> std::result::Result<Unique, E> {
                Ok(Unique(v.into()))
            }
            fn visit_f64<E>(self, v: f64) -> std::result::Result<Unique, E> {
                Ok(Unique(v.into()))
            }
        }
        d.deserialize_any(Fields)
    }
}
pub fn parse(bytes: &[u8]) -> Result<Value> {
    Ok(serde_json::from_slice::<Unique>(bytes)?.0)
}

// Keep the same exponent width as the pinned authoring JSON.
pub fn encode(v: &Value) -> Result<Vec<u8>> {
    let mut line = crate::fleet::prepare::encode_line(v)?;
    line.pop();
    Ok(line)
}

pub fn local(path: &Path) -> Result<Value> {
    let path = path.canonicalize()?;
    let base = path.parent().ok_or("invalid path")?;
    let mut v = parse(&fs::read(&path)?)?;
    if !v.is_object() {
        return Err("expected a definition".into());
    }
    for key in [
        "detail",
        "native",
        "materials",
        "faceMaterials",
        "faceTextures",
    ] {
        if let Some(obj) = v[key].as_object()
            && obj.len() == 1
            && let Some(file) = obj.get("file")
        {
            let rel = Path::new(string(file)?);
            if rel.is_absolute() {
                return Err("absolute reference".into());
            }
            let path = base.join(rel).canonicalize()?;
            if !path.starts_with(base) {
                return Err("reference outside definition folder".into());
            }
            v[key] = parse(&fs::read(path)?)?;
        }
    }
    Ok(v)
}

fn leader(parents: &mut [usize], mut i: usize) -> usize {
    while parents[i] != i {
        parents[i] = parents[parents[i]];
        i = parents[i]
    }
    i
}
pub fn prepare(mut v: Value) -> Result<Value> {
    let mut next = 0;
    for k in ["detail", "native"] {
        if !v[k].is_object() {
            return Err("missing mesh".into());
        }
        if let Some(groups) = v[k].get("groups") {
            for g in array(groups)? {
                next = next.max(index(g)?.checked_add(1).ok_or("group overflow")?);
            }
        }
    }
    for k in ["detail", "native"] {
        let m = &mut v[k];
        if m.get("groups").is_some() {
            continue;
        }
        let n = array(&m["vertices"])?.len();
        let mut parents: Vec<_> = (0..n).collect();
        for f in array(&m["triangles"])? {
            let [a, b, c] = face(f, n)?.map(|i| leader(&mut parents, i));
            parents[b] = a;
            parents[c] = a;
        }
        let mut labels = HashMap::new();
        next.checked_add(n).ok_or("group overflow")?;
        m["groups"] = Value::Array(
            (0..n)
                .map(|i| {
                    let id = next + labels.len();
                    Value::from(*labels.entry(leader(&mut parents, i)).or_insert(id))
                })
                .collect(),
        );
        next += labels.len();
    }
    Ok(v)
}

pub fn example() -> Result<Value> {
    let folder = super::package::data().join("assets/fleet/sh023");
    let meta = parse(&fs::read(folder.join("SOURCE-GEOMETRY.json"))?)?;
    let read = |name: &str| -> Result<Vec<u8>> {
        let bytes = fs::read(folder.join(name))?;
        let pin = meta["pins"]
            .get(name)
            .unwrap_or(&meta["outputs"][name]["sha256"]);
        if fleet::sha(&bytes) != string(pin)? {
            return Err(format!("changed reference {name}").into());
        }
        Ok(bytes)
    };
    let model = fleet::model(&read("resource.toml")?)?;
    let physics = parse(&read("engineering.json")?)?;
    let design = &model["design"];
    let blob = read("source.vertices")?;
    let indices = read("source-triangles.bin")?;
    let groups = read("source-piece-membership.bin")?;
    let nd = index(&meta["detail"]["vertices"])?;
    let nf = index(&meta["detail"]["faces"])?;
    let mut points = Vec::new();
    let mut faces = Vec::new();
    let body = blob.get(16..).ok_or("invalid header")?;
    if !body.len().is_multiple_of(24) || !indices.len().is_multiple_of(12) {
        return Err("truncated reference mesh".into());
    }
    for chunk in body.as_chunks::<24>().0 {
        let mut p = Vec::new();
        for x in chunk.as_chunks::<8>().0 {
            p.push(f64::from_le_bytes(*x))
        }
        points.push(p);
    }
    for (i, chunk) in indices.as_chunks::<12>().0.iter().enumerate() {
        let mut f = Vec::new();
        for x in chunk.as_chunks::<4>().0 {
            f.push(
                (u32::from_le_bytes(*x) as usize)
                    .checked_sub(if i < nf { 0 } else { nd })
                    .ok_or("invalid native index")?,
            )
        }
        faces.push(f);
    }
    if groups.len() != points.len() || nd > points.len() || nf > faces.len() {
        return Err("truncated source".into());
    }
    let mut materials = Vec::new();
    for m in array(&design["materials"])? {
        let rgba = u32::try_from(index(&m["colour"])?)?.to_be_bytes();
        materials.push(
            json!({"name":m["name"],"rgb":rgba[..3],"alpha":rgba[3],"emissive":m["emissive"]}),
        );
    }
    let textures = array(&design["faceTextures"])?
        .iter()
        .map(|f| {
            let tex = f["texture"]
                .as_u64()
                .map_or(&Value::Null, |i| &design["textures"][i as usize]["asset"]);
            json!({"uv":f["uv"],"texture":tex})
        })
        .collect::<Vec<_>>();
    let tensor = array(&physics["inertiaAboutCentreOfMassKgM2"])?;
    let probes = [
        (
            "Axial bow gap",
            json!([0, -1.45, 18.5]),
            json!([0, -1.45, 8.5]),
        ),
        (
            "Lateral bow gap",
            json!([2.35, -1.4, 12]),
            json!([-2.35, -1.4, 12]),
        ),
        (
            "Port shoulder",
            json!([-2.25, -1.45, 17.5]),
            json!([-2.25, -1.45, 8.75]),
        ),
        (
            "Starboard shoulder",
            json!([2.25, -1.45, 17.5]),
            json!([2.25, -1.45, 8.75]),
        ),
    ]
    .map(|(name, a, b)| json!({"name":name,"start":a,"end":b,"radiusMetres":0.1}));
    Ok(
        json!({"schema":1,"id":model["id"],"name":model["name"],"metresPerUnit":1,
 "roundingMetres":parse(&read("PIECES.json")?)?["roundingMetres"],
 "detail":{"vertices":points[..nd],"triangles":faces[..nf],"groups":groups[..nd]},
 "native":{"vertices":points[nd..],"triangles":faces[nf..],"groups":groups[nd..]},
 "materials":materials,"faceMaterials":design["faceMaterials"],"faceTextures":textures,
 "engineering":{"massKg":physics["dryMassKilograms"],"centerOfMass":physics["centreOfMassMetres"],"inertia":tensor.chunks(3).collect::<Vec<_>>()},
 "flight":{"maxSpeed":model["game"]["speed"]},"clearances":probes,
 "provenance":{"sourceId":"SH023","revision":meta["legacyRevision"],"sourceHashes":meta["pins"],"derivedHashes":meta["outputs"],"license":String::from_utf8(read("LICENSE")?)?,"originalMetresPerUnit":meta["metresPerSourceUnit"]}}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unambiguous_fields() -> Result<()> {
        assert!(parse(br#"{"a":[{"x":1,"x":2}]}"#).is_err());
        assert!(parse(b"1e999").is_err());
        let v = parse(br#"[1,2.0,1e-07,true,null,"test"]"#)?;
        assert_eq!(parse(&encode(&v)?)?, v);
        Ok(())
    }
    #[test]
    fn isolated_groups() -> Result<()> {
        let v =
            json!({"detail":{"groups":[40]},"native":{"vertices":[0,1,2,3],"triangles":[[0,1,2]]}});
        let mut g = prepare(v)?;
        assert_eq!(g["native"]["groups"], json!([41, 41, 41, 42]));
        g["detail"]["groups"] = json!([-1]);
        assert!(prepare(g).is_err());
        Ok(())
    }
}
