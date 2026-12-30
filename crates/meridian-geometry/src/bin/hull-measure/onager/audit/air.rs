//! Measure the original SH008–SH041 clearance and opposite-mesh witnesses.
//! Only local triangle indices are retained. Geometry comes from the hashed
//! asset streams and every fan must pass the independent radial proof.
use super::*;
mod certified;
mod copper;
mod goshawk;
mod measure;
pub(super) use measure::farthest;
pub(super) use report::encode;
mod newt;
mod report;
mod scout;
#[cfg(test)]
mod tests;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    certificates: Option<BTreeMap<String, String>>,
    folder: String,
    facets: BTreeMap<usize, Vec<[i64; 5]>>,
    nominees: Vec<Option<[usize; 2]>>,
    opposite: Vec<[usize; 2]>,
    inputs: BTreeMap<String, String>,
    levels: [[usize; 2]; 2],
    count: usize,
    domain: String,
    targets: [i64; 2],
    topology: String,
}
fn counted(words: &[usize], n: usize) -> ResultOf<Vec<Vec<usize>>> {
    let mut cursor = words;
    let mut out = vec![];
    for _ in 0..n {
        let (&len, tail) = cursor.split_first().ok_or("missing piece size")?;
        let (ids, rest) = tail.split_at_checked(len).ok_or("truncated support")?;
        out.push(ids.to_vec());
        cursor = rest;
    }
    if !cursor.is_empty() {
        return Err("trailing support data".into());
    }
    Ok(out)
}
fn load(id: &str, p: &Plan) -> ResultOf<Source> {
    load_from(id, p, |name| {
        Ok(fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/fleet")
                .join(id)
                .join(name),
        )?)
    })
}
fn load_from(id: &str, p: &Plan, read: impl Fn(&str) -> ResultOf<Vec<u8>>) -> ResultOf<Source> {
    if !p.folder.starts_with(&format!("{id}-"))
        || p.nominees.len() != p.count * 2
        || p.facets.keys().any(|k| *k >= 2 * p.count)
    {
        return Err("invalid support profile".into());
    }
    let mut files = BTreeMap::new();
    for (name, pin) in &p.inputs {
        let data = read(name)?;
        check(&data, pin)?;
        files.insert(name.as_str(), data);
    }
    if !matches!(id, "sh008" | "sh009") {
        let bytes = files
            .get("SOURCE-GEOMETRY.json")
            .ok_or("missing manifest")?;
        let manifest: Value = serde_json::from_slice(bytes)?;
        for (name, data) in &files {
            if *name == "SOURCE-GEOMETRY.json" {
                continue;
            }
            let pin = (if matches!(id, "sh036" | "sh041") {
                &manifest["provenance"]["derivedHashes"]
            } else {
                &manifest["outputs"]
            })
            .get(*name)
            .ok_or("missing output claim")?;
            {
                check(data, pin["sha256"].as_str().ok_or("missing input pin")?)?;
                if pin["bytes"] != data.len() {
                    return Err("changed input size".into());
                }
            }
        }
    }
    let [[n, f], [m, g]] = p.levels;
    let raw = &files["source.vertices"];
    let magic = format!("M{}V1", id.to_uppercase());
    let mut cloud = if id == "sh037" {
        if raw[16..20] != 272u32.to_le_bytes() {
            return Err("changed authored hull".into());
        }
        input::stream(
            &raw[..16]
                .iter()
                .chain(&raw[20..20 + (n + m) * 24])
                .copied()
                .collect::<Vec<_>>(),
            &magic,
            [n, m],
        )?
    } else {
        input::stream(raw, &magic, [n, m])?
    };
    if id == "sh037" {
        cloud.extend(input::triples(
            &raw[20 + (n + m) * 24..],
            f64::from_le_bytes,
        )?)
    }
    let faces = input::triples(&files["source-triangles.bin"], |b| {
        u32::from_le_bytes(b) as usize
    })?;
    if faces.len() != f + g + if id == "sh037" { 512 } else { 0 }
        || faces.iter().enumerate().any(|(i, t)| {
            t.iter().any(|v| {
                !if i < f {
                    (0..n).contains(v)
                } else if i < f + g {
                    (n..n + m).contains(v)
                } else {
                    (n + m..cloud.len()).contains(v)
                }
            })
        })
    {
        return Err("invalid triangle ranges".into());
    }
    let layout: Value = serde_json::from_slice(
        &files[if id == "sh008" {
            "COMPONENT-PIECES.json"
        } else if id == "sh009" {
            "SHIELD-PARTITION.json"
        } else {
            "PIECES.json"
        }],
    )?;
    let labels: Vec<String> = if id == "sh012" {
        layout
            .as_array()
            .ok_or("missing layout")?
            .iter()
            .map(|v| serde_json::from_value(v["piece"].clone()))
            .collect::<Result<_, _>>()?
    } else {
        serde_json::from_value(layout["pieces"].clone())?
    };
    if labels.len() != p.count {
        return Err("changed support labels".into());
    }
    let groups = if id == "sh012" {
        let (words, tail) = files["piece-indices.bin"][12..].as_chunks::<4>();
        if !tail.is_empty() {
            return Err("invalid span table".into());
        }
        counted(
            &words
                .iter()
                .map(|&x| u32::from_le_bytes(x) as usize)
                .collect::<Vec<_>>(),
            p.count,
        )?
    } else {
        let data = &files["source-piece-membership.bin"];
        if id == "sh016" {
            let (words, tail) = data.as_chunks::<2>();
            if !tail.is_empty() {
                return Err("invalid short span table".into());
            }
            counted(
                &words
                    .iter()
                    .map(|&x| u16::from_le_bytes(x) as usize)
                    .collect::<Vec<_>>(),
                p.count,
            )?
        } else {
            if data.len() != cloud.len() {
                return Err("invalid membership".into());
            }
            let mut groups = vec![vec![]; p.count];
            for (i, &slot) in data.iter().enumerate() {
                let group = groups.get_mut(usize::from(slot)).ok_or("invalid support")?;
                if id != "sh037" || i >= n + m {
                    group.push(i)
                }
            }
            groups
        }
    };
    if groups
        .iter()
        .any(|g| g.is_empty() || g.iter().any(|&i| i >= cloud.len()))
    {
        return Err("unbound support".into());
    }
    if matches!(id, "sh008" | "sh036" | "sh041") {
        let membership = &files["source-piece-membership.bin"];
        if cloud.iter().flatten().any(|v| v.abs() >= 32.)
            || faces
                .iter()
                .any(|f| f.iter().any(|&i| membership[i] != membership[f[0]]))
        {
            return Err("source triangle crosses supports or exceeds grid".into());
        }
    }
    Ok(Source {
        revision: Value::Null,
        cloud,
        faces,
        groups,
        labels,
    })
}
pub(crate) fn run(args: &[String]) -> ResultOf<()> {
    if args.len() > 2 {
        return Err("too many arguments".into());
    }
    let plans: BTreeMap<String, Plan> = serde_json::from_str(include_str!("../air/profiles.json"))?;
    let id = args.first().ok_or("missing hull")?;
    if id == "sh008" && args.len() == 1 {
        return goshawk::run();
    }
    if id == "sh038" && args.len() == 1 {
        println!("{}", encode(&copper::audit()?)?);
        return Ok(());
    }
    if id == "sh040" {
        return newt::run(args.get(1).map(String::as_str));
    }
    let p = plans.get(id).ok_or("unknown surface measurement")?;
    let source = if id == "sh033" {
        scout::load(p)?
    } else {
        load(id, p)?
    };
    if let Some(mode @ ("--certified-fit" | "--certified-difference" | "--unsplit")) =
        args.get(1).map(String::as_str)
    {
        println!("{}", certified::run(p, source, mode)?);
        return Ok(());
    }
    let result = match args.get(1).map(String::as_str) {
        None | Some("--samples-only") if args.len() == 1 || id == "sh036" => {
            let data = fs::read(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("src/bin/hull-measure/onager/air")
                    .join(format!("{id}.json")),
            )?;
            check(&data, &p.topology)?;
            let pieces = source.rebuild(&data, p.count)?;
            measure::fit(id, p, &source, &pieces, args.len() > 1)?
        }
        Some("--difference") => measure::difference(id, p, &source)?,
        _ => return Err("unexpected surface mode".into()),
    };
    if id == "sh033" {
        println!("{}", serde_json::to_string_pretty(&result)?);
        return Ok(());
    }
    println!("{}", report::encode(&result)?);
    Ok(())
}
