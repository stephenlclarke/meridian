use super::*;
use std::collections::HashMap;

pub type Outputs = Vec<(&'static str, Vec<u8>)>;
pub const INPUTS: [&str; 6] = [
    "resource.toml",
    "original-design.toml",
    "ownership.json",
    "physical.json",
    "LICENSE",
    "contract.toml",
];

pub fn authenticate(inputs: &Outputs) -> Result<()> {
    let pins: Value = serde_json::from_str(include_str!("pins.json"))?;
    ensure!(
        inputs.iter().map(|p| p.0).eq(INPUTS),
        "incomplete Mule inputs"
    );
    for (name, data) in inputs {
        ensure!(sha(data) == pins[*name], "changed Mule input: {name}");
    }
    Ok(())
}
pub fn model(data: &[u8]) -> Result<Value> {
    Ok(serde_json::to_value(toml::from_str::<toml::Value>(
        std::str::from_utf8(data)?,
    )?)?)
}
pub fn validate(source: &Value, original: &Value, nv: usize, nf: usize) -> Result<()> {
    ensure!(
        source == original,
        "selected resource differs from original design"
    );
    ensure!(
        array(&source["vertices"])?.len() == nv && array(&source["faces"])?.len() == nf,
        "source cardinality"
    );
    ensure!(
        source["license"] == "MIT" && source["appearanceLicense"] == "MIT",
        "original source notices"
    );
    Ok(())
}
pub fn point(values: &Value, out: &mut Vec<u8>) -> Result<()> {
    let coords = array(values)?;
    ensure!(coords.len() == 3, "coordinate arity");
    for x in coords {
        out.extend(num(x)?.to_le_bytes());
    }
    Ok(())
}

#[derive(Default)]
pub struct Pieces {
    current: u8,
    pannier: u8,
}
type Wells = HashMap<(String, String), u8>;
impl Pieces {
    pub fn assign(&mut self, model: &str, name: &str, wells: &mut Wells) -> Result<u8> {
        self.current = match name {
            "pannier connected structural support" if self.pannier < 6 => 1 + 2 * self.pannier,
            "pannier pressure envelope" if self.pannier < 6 => {
                self.pannier += 1;
                2 * self.pannier
            }
            "pannier connected structural support" | "pannier pressure envelope" => {
                return Err("too many panniers".into());
            }
            "cockpit glazing envelope" => 13,
            n if n.starts_with("engine_pair/negative side/") => 14,
            n if n.starts_with("engine_pair/positive side/") => 15,
            _ => self.current,
        };
        let piece = match name {
            n if n.starts_with("body primary pressure envelope/service-well-") => {
                let key = (
                    model.to_owned(),
                    n.split('/').nth(1).ok_or("missing well")?.to_owned(),
                );
                let next = u8::try_from(16 + wells.len())?;
                *wells.entry(key).or_insert(next)
            }
            "body primary pressure envelope/longitudinal-service-strut-0" => 32,
            "body primary pressure envelope/longitudinal-service-strut-1" => 33,
            "body primary pressure envelope" => {
                ensure!(self.current == 0, "misplaced body");
                0
            }
            _ => {
                ensure!(
                    (1..16).contains(&self.current),
                    "missing structural group {name}"
                );
                self.current
            }
        };
        Ok(piece)
    }
    pub fn finish(&self) -> Result<()> {
        ensure!(self.pannier == 6, "pannier operation count");
        Ok(())
    }
}
pub fn membership(wells: &Wells, groups: &[u8]) -> Result<()> {
    ensure!(wells.len() == 16, "body well assembly count");
    ensure!(
        (0..34).all(|p| groups.contains(&p)) && groups.iter().all(|p| *p < 34),
        "piece membership"
    );
    Ok(())
}
pub fn triangles(
    faces: &[Value],
    vertices: std::ops::Range<usize>,
    offset: usize,
    out: &mut Vec<u8>,
) -> Result<()> {
    for face in faces {
        let indices = array(face)?;
        ensure!(indices.len() == 3, "triangle arity");
        for idx in indices {
            let i = index(idx)?;
            ensure!(
                vertices.contains(&i),
                "triangle crosses its creator component range"
            );
            out.extend(u32::try_from(i + offset)?.to_le_bytes());
        }
    }
    Ok(())
}
pub fn ranges(parts: &[Value], nv: usize, nf: usize) -> Result<()> {
    let (mut v, mut f) = (0usize, 0usize);
    for p in parts {
        ensure!(
            v == index(&p["vertexStart"])? && f == index(&p["faceStart"])?,
            "component ranges not complete and ordered"
        );
        v = v
            .checked_add(index(&p["vertexCount"])?)
            .ok_or("vertex overflow")?;
        f = f
            .checked_add(index(&p["faceCount"])?)
            .ok_or("face overflow")?;
    }
    ensure!((v, f) == (nv, nf), "lost original component membership");
    Ok(())
}

pub fn encode(mut outputs: Outputs) -> Result<(Outputs, Value)> {
    authenticate(&outputs)?;
    let source = model(&outputs[0].1)?;
    let original = model(&outputs[1].1)?;
    let owner: Value = serde_json::from_slice(&outputs[2].1)?;
    let mut vertices = b"MSH001V1".to_vec();
    vertices.extend(4360u32.to_le_bytes());
    vertices.extend(984u32.to_le_bytes());
    let mut faces = Vec::new();
    let mut groups = json!({});
    let mut wells = Wells::new();
    let mut members = Vec::new();
    for (name, offset, nv, nf, np) in [
        ("design", 0, 4360, 7236, 371),
        ("nativeDesign", 4360, 984, 1772, 49),
    ] {
        let data = &source[name];
        validate(data, &original[name], nv, nf)?;
        for xyz in array(&data["vertices"])? {
            point(xyz, &mut vertices)?;
        }
        let parts = array(&owner["models"][name]["parts"])?;
        ensure!(parts.len() == np, "component count {name}");
        ranges(parts, nv, nf)?;
        let mut pieces = Pieces::default();
        let mut rows = Vec::new();
        for part in parts {
            let piece = pieces.assign(name, string(&part["name"])?, &mut wells)?;
            let v = index(&part["vertexStart"])?;
            let count = index(&part["vertexCount"])?;
            let f = index(&part["faceStart"])?;
            let end = f + index(&part["faceCount"])?;
            triangles(
                &array(&data["faces"])?[f..end],
                v..v + count,
                offset,
                &mut faces,
            )?;
            members.extend(std::iter::repeat_n(piece, count));
            rows.push(json!({"component":part["index"],"name":part["name"],"piece":piece,"vertexStart":v,"vertexCount":count,"faceStart":f,"faceCount":end-f}));
        }
        pieces.finish()?;
        groups[name] = rows.into();
    }
    membership(&wells, &members)?;
    outputs.extend([
        ("all-source.vertices", vertices),
        ("source-triangles.bin", faces),
        ("source-piece-membership.bin", members),
        ("COMPONENT-PIECES.json", pretty(&groups)?),
    ]);
    let mut manifest: Value = serde_json::from_str(include_str!("manifest-template.json"))?;
    ensure!(
        manifest["authorityArchiveSHA256"] == import::ARCHIVE,
        "wrong archive pin"
    );
    for (name, bytes) in &outputs {
        manifest["files"][*name] = json!({"bytes":bytes.len(),"sha256":sha(bytes)});
    }
    outputs.push(("MANIFEST.json", pretty(&manifest)?));
    Ok((outputs, groups))
}
pub fn verify(root: &Path) -> Result<Value> {
    let inputs = INPUTS
        .iter()
        .map(|name| Ok((*name, read(root, &format!("{ASSET}/{name}"))?)))
        .collect::<Result<_>>()?;
    let (outputs, groups) = encode(inputs)?;
    import::publish(root, &outputs, true)?;
    Ok(groups)
}
