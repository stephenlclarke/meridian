use super::*;
pub(super) fn verify(raw: &[u8], source: &Value) -> Result<[usize; 4]> {
    let m = Mesh::new(source, 1.)?;
    let mut counts = [0; 4];
    assert_eq!(raw.len(), 16 + 168 * m.triangles.len());
    let mut corners = raw[16..].as_chunks::<56>().0.iter();
    for (i, f) in m.triangles.iter().enumerate() {
        let mat = &source["materials"][index(&source["faceMaterials"][i])?];
        let col = index(&mat["colour"])?;
        let rgba = [24, 16, 8, 0].map(|k| ((col >> k) & 255usize) as f64 / 255.);
        let tx = &source["faceTextures"][i];
        let slot = tx["texture"].as_i64().ok_or("invalid texture")?;
        counts[if slot == -1 {
            3
        } else {
            usize::try_from(slot)?
        }] += 1;
        let [a, b, c] = f.map(|j| m.points[j]);
        let [u, v] = [b, c].map(|p| [p[0] - a[0], p[1] - a[1], p[2] - a[2]]);
        let n = [(1, 2), (2, 0), (0, 1)].map(|(j, k)| u[j] * v[k] - u[k] * v[j]);
        let length = n[0].hypot(n[1]).hypot(n[2]);
        for (j, &vertex) in f.iter().enumerate() {
            let row = corners.next().ok_or("missing corner")?;
            let uv: [f64; 2] = serde_json::from_value(tx["uv"][j].clone())?;
            for (word, value) in row[..48].as_chunks::<4>().0.iter().zip(
                m.points[vertex]
                    .into_iter()
                    .chain(n.map(|x| x / length))
                    .chain(rgba)
                    .chain(uv),
            ) {
                assert_eq!(*word, (value as f32).to_le_bytes());
            }
            assert_eq!(row[48..52], (slot as u32).to_le_bytes());
            assert_eq!(row[52..], u32::from(mat["emissive"] == true).to_le_bytes());
        }
    }
    assert!(corners.next().is_none());
    Ok(counts)
}
