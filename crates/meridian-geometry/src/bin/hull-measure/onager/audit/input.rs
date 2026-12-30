//! Authenticate the independent streams before constructing local supports.
use super::*;
use std::collections::BTreeSet;

pub(super) struct Source {
    pub revision: Value,
    pub cloud: Vec<V>,
    pub faces: Vec<[usize; 3]>,
    pub groups: Vec<Vec<usize>>,
    pub labels: Vec<String>,
}
pub(super) fn triples<const N: usize, T>(
    bytes: &[u8],
    decode: impl Fn([u8; N]) -> T,
) -> ResultOf<Vec<[T; 3]>> {
    let (chunks, extra) = bytes.as_chunks::<N>();
    if !extra.is_empty() || chunks.len() % 3 != 0 {
        return Err("truncated triples".into());
    }
    Ok(chunks
        .as_chunks::<3>()
        .0
        .iter()
        .map(|c| from_fn(|k| decode(c[k])))
        .collect())
}
pub(super) fn stream(bytes: &[u8], magic: &str, counts: [usize; 2]) -> ResultOf<Vec<V>> {
    if bytes.len() != 16 + counts.iter().sum::<usize>() * 24
        || &bytes[..8] != magic.as_bytes()
        || bytes[8..16] != counts.map(|n| (n as u32).to_le_bytes()).as_flattened()[..]
    {
        return Err("wrong stream header".into());
    }
    let points = triples(&bytes[16..], f64::from_le_bytes)?;
    if points.iter().flatten().any(|x| !x.is_finite()) {
        return Err("nonfinite coordinate".into());
    }
    Ok(points)
}
impl Source {
    pub(super) fn load(id: &str, s: &Profile, dir: &Path) -> ResultOf<Self> {
        Self::decode(id, s, |name| Ok(fs::read(dir.join(name))?))
    }
    pub(super) fn decode(
        id: &str,
        s: &Profile,
        read: impl Fn(&str) -> ResultOf<Vec<u8>>,
    ) -> ResultOf<Self> {
        let bytes = read("MANIFEST.json")?;
        let manifest: Value = serde_json::from_slice(&bytes)?;
        if manifest["id"] != id.to_uppercase() {
            return Err("wrong surface audit identity".into());
        }
        check(&bytes, &s.manifest)?;
        let get = |file: &str| -> ResultOf<Vec<u8>> {
            let pin = &manifest["encoded"][file];
            let data = read(file)?;
            if data.len() != pin["bytes"].as_u64().ok_or("missing file size")? as usize {
                return Err("changed surface audit length".into());
            }
            check(&data, pin["sha256"].as_str().ok_or("missing stream pin")?)?;
            Ok(data)
        };
        let [[n, f, _], [m, g, _]] = s.levels;
        let cloud = stream(&get("source.vertices")?, &s.magic, [n, m])?;
        let faces = triples(&get("source-triangles.bin")?, |v| {
            u32::from_le_bytes(v) as usize
        })?;
        if faces.len() != f + g
            || faces
                .iter()
                .enumerate()
                .any(|(k, row)| row.iter().any(|&i| i >= n + m || (k < f) != (i < n)))
        {
            return Err("invalid source domain".into());
        }
        let labels: Value = serde_json::from_slice(&get("COMPONENT-PIECES.json")?)?;
        let labels: Vec<String> = serde_json::from_value(labels["pieces"].clone())?;
        if labels.len() != s.count {
            return Err("wrong support count".into());
        }
        let mut groups = vec![BTreeSet::new(); s.count];
        let owners = if id == "sh019" {
            let support = stream(&get("support.vertices")?, "MSH019S1", [3104, 204])?;
            let data = get("support-source-indices.bin")?;
            let slots = get("support-piece-membership.bin")?;
            if data.len() != support.len() * 4 || slots.len() != support.len() {
                return Err("wrong support dimensions".into());
            }
            for (k, raw) in data.as_chunks::<4>().0.iter().enumerate() {
                let i = u32::from_le_bytes(*raw) as usize;
                if i >= cloud.len()
                    || (k < 3104) != (i < n)
                    || cloud[i].map(f64::to_bits) != support[k].map(f64::to_bits)
                    || !groups
                        .get_mut(usize::from(slots[k]))
                        .ok_or("invalid support")?
                        .insert(i)
                {
                    return Err("changed or repeated canonical point".into());
                }
            }
            get("source-face-membership.bin")?
        } else {
            let slots = get("source-piece-membership.bin")?;
            if slots.len() != cloud.len() {
                return Err("invalid local partition".into());
            }
            for (i, &slot) in slots.iter().enumerate() {
                groups
                    .get_mut(usize::from(slot))
                    .ok_or("invalid source assignment")?
                    .insert(i);
            }
            faces.iter().map(|t| slots[t[0]]).collect()
        };
        if owners.len() != faces.len()
            || groups.iter().any(BTreeSet::is_empty)
            || groups.iter().flatten().collect::<BTreeSet<_>>().len() != cloud.len()
        {
            return Err("incomplete local supports".into());
        }
        for (t, slot) in faces.iter().zip(owners) {
            let group = groups.get(usize::from(slot)).ok_or("unknown face group")?;
            if t.iter().any(|i| !group.contains(i)) {
                return Err("face escapes source group".into());
            }
        }
        Ok(Self {
            revision: manifest["legacyRevision"].clone(),
            cloud,
            faces,
            groups: groups
                .into_iter()
                .map(|g| g.into_iter().collect())
                .collect(),
            labels,
        })
    }
}
