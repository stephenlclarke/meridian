use super::*;
use std::collections::BTreeSet;

#[derive(Default)]
pub struct Piece {
    pub points: Vec<Point>,
    pub faces: Vec<Triangle>,
}
pub struct Hull {
    pub points: Vec<Point>,
    pub pieces: Vec<Piece>,
    pub triangles: usize,
    pub digest: String,
}

pub fn pin(file: &Path, digest: &str) -> Result<Vec<u8>> {
    let bytes = fs::read(file)?;
    require(
        sha(&bytes) == digest,
        &format!("fixture changed: {}", file.display()),
    )?;
    Ok(bytes)
}
pub fn points(data: &[u8]) -> Result<Vec<Point>> {
    require(data.len().is_multiple_of(24), "incomplete point")?;
    let mut out = vec![];
    for chunk in data.as_chunks::<24>().0 {
        let mut p = [0.; 3];
        for (x, bytes) in p.iter_mut().zip(chunk.as_chunks::<8>().0) {
            *x = f64::from_le_bytes(*bytes);
        }
        require(p.iter().all(|x| x.is_finite()), "invalid coordinates")?;
        out.push(p);
    }
    Ok(out)
}
fn indices(data: &[u8]) -> Result<Vec<usize>> {
    require(data.len().is_multiple_of(4), "incomplete index")?;
    Ok(data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| u32::from_le_bytes(*b) as usize)
        .collect())
}
pub fn faces(data: &[u8], n: usize) -> Result<Vec<[usize; 3]>> {
    let ids = indices(data)?;
    require(
        ids.len().is_multiple_of(3) && ids.iter().all(|&i| i < n),
        "triangle index",
    )?;
    Ok(ids.as_chunks::<3>().0.to_vec())
}
pub fn header(data: &[u8], magic: &str, counts: [usize; 2]) -> Result<()> {
    require(
        data.len() >= 16 && data.starts_with(magic.as_bytes()) && indices(&data[8..16])? == counts,
        "invalid mesh header",
    )
}

pub(super) fn read(root: &Path, c: &Case) -> Result<Hull> {
    let folder = root.join("assets/fleet").join(c.hull.to_lowercase());
    let doc: Value = serde_json::from_slice(&pin(&folder.join("MANIFEST.json"), &c.manifest_sha)?)?;
    require(doc["id"] == c.hull, "wrong hull")?;
    let digest = |name: &str| string(&doc["encoded"][name]["sha256"]);
    let asset = |name: &str| pin(&folder.join(name), digest(name)?);
    let raw = asset("source.vertices")?;
    let [[nv, nf], [mv, mf]] = c.counts;
    header(&raw, &format!("M{}V1", c.hull), [nv, mv])?;
    let vertices = points(&raw[16..])?;
    let faces = faces(&asset("source-triangles.bin")?, vertices.len())?;
    require(
        vertices.len() == nv + mv && faces.len() == nf + mf,
        "incomplete canonical domains",
    )?;
    let mut pieces: Vec<_> = (0..c.piece_count).map(|_| Piece::default()).collect();
    if c.hull == "SH019" {
        // Gazelle supports reuse canonical points across piece boundaries. Every
        // support index remains in its original domain and is unique per piece.
        let raw = asset("support.vertices")?;
        header(&raw, "MSH019S1", [3104, 204])?;
        let support = points(&raw[16..])?;
        let ids = indices(&asset("support-source-indices.bin")?)?;
        let membership = asset("support-piece-membership.bin")?;
        let owners = asset("source-face-membership.bin")?;
        let labels: Value = serde_json::from_slice(&asset("COMPONENT-PIECES.json")?)?;
        require(
            array(&labels["pieces"])?.len() == pieces.len(),
            "piece labels",
        )?;
        require(
            ids.len() == 3308
                && support.len() == ids.len()
                && membership.len() == ids.len()
                && owners.len() == faces.len(),
            "incomplete support mapping",
        )?;
        let mut used = vec![BTreeSet::new(); pieces.len()];
        for (i, (&id, &group)) in ids.iter().zip(&membership).enumerate() {
            let g = usize::from(group);
            require(
                g < pieces.len()
                    && id < vertices.len()
                    && (i < 3104) == (id < nv)
                    && support[i].map(f64::to_bits) == vertices[id].map(f64::to_bits)
                    && used[g].insert(id),
                "changed or repeated support",
            )?;
            pieces[g].points.push(support[i]);
        }
        for (i, (face, &group)) in faces.iter().zip(&owners).enumerate() {
            let g = usize::from(group);
            require(
                g < pieces.len()
                    && face
                        .iter()
                        .all(|j| (i < nf) == (*j < nv) && used[g].contains(j)),
                "triangle outside support",
            )?;
            pieces[g].faces.push(face.map(|j| vertices[j]));
        }
        require(
            used.into_iter().flatten().collect::<BTreeSet<_>>().len() == vertices.len(),
            "incomplete source coverage",
        )?;
    } else {
        let membership = asset("source-piece-membership.bin")?;
        require(
            membership.len() == vertices.len()
                && membership.iter().all(|&g| usize::from(g) < pieces.len()),
            "invalid membership",
        )?;
        for (&p, &g) in vertices.iter().zip(&membership) {
            pieces[usize::from(g)].points.push(p);
        }
        for face in &faces {
            let g = membership[face[0]];
            require(
                face.iter().all(|&i| membership[i] == g),
                "triangle outside piece",
            )?;
            pieces[usize::from(g)].faces.push(face.map(|i| vertices[i]));
        }
    }
    require(pieces.iter().all(|p| !p.points.is_empty()), "empty piece")?;
    Ok(Hull {
        points: vertices,
        pieces,
        triangles: faces.len(),
        digest: digest("source.vertices")?.into(),
    })
}
