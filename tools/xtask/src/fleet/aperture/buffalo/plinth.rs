use super::*;
fn corners(vertices: &[P], mask: usize) -> Result<[P; 2]> {
    let b = contact::bounds(vertices)?;
    let expected = (0..8)
        .map(|i| from_fn(|j| b[(i >> j) & 1][j].clone()))
        .collect::<BTreeSet<P>>();
    if expected.len() != mask || vertices.iter().cloned().collect::<BTreeSet<_>>() != expected {
        return Err("changed deck or plinth corners".into());
    }
    Ok(b)
}
pub(super) fn verify(id: &str, r: &Value, p: &[P], spec: &Value) -> Result<Value> {
    let slice = |key: &str| -> Result<&[P]> {
        p.get(limits(&spec[key])?)
            .ok_or("wrong plinth section".into())
    };
    let body = slice("detailedVertices")?;
    if body != slice("nativeVerticesGlobal")? {
        return Err("different native plinth".into());
    }
    let deck = corners(slice("deckVertices")?, 8)?;
    let [lo, hi] = contact::bounds(body)?;
    let ring = |y: &Q| {
        corners(
            &body
                .iter()
                .filter(|p| p[1] == *y)
                .cloned()
                .collect::<Vec<_>>(),
            4,
        )
    };
    let (bottom, top) = (ring(&lo[1])?, ring(&hi[1])?);
    let height = &hi[1] - &lo[1];
    let inside = |v: &P| {
        if v[1] <= lo[1] || v[1] >= hi[1] {
            return false;
        }
        let t = (&v[1] - &lo[1]) / &height;
        let edge = |k: usize, j: usize| &bottom[k][j] + (&top[k][j] - &bottom[k][j]) * &t;
        [0, 2]
            .into_iter()
            .all(|j| edge(0, j) < v[j] && v[j] < edge(1, j))
    };
    let start = if id == "sh013" {
        [-5, 128, 255]
    } else {
        [-5, 181, 380]
    };
    for i in 0..8 {
        let v = from_fn(|j| Q::new(Z::from(start[j] + 10 * ((i >> j) & 1)), Z::from(20)));
        if !inside(&v) || (0..3).any(|j| v[j] <= deck[0][j] || v[j] >= deck[1][j]) {
            return Err("no strict deck joint".into());
        }
    }
    let face = |key: &str, label: &str| -> Result<[usize; 3]> {
        let m = &r[key];
        let i = index(&spec[label])?;
        if m["faceMaterials"][i] != 2 || index(&m["materials"][2]["colour"])? & 255 != 255 {
            return Err("translucent lower cabin".into());
        }
        Ok(serde_json::from_value(m["faces"][i].clone())?)
    };
    let f = face("design", "detailedCabinFace")?;
    let centre = from_fn(|j| f.iter().map(|&i| &p[i][j]).sum::<Q>() / Z::from(3));
    let v = index(&spec["nativeVertex"])?;
    let anchor = &p[2056 + v];
    if !face("nativeDesign", "nativeCabinFace")?.contains(&v) || !inside(&centre) || !inside(anchor)
    {
        return Err("opaque cabin lost intersection".into());
    }
    Ok(
        json!({"heightMetres":real(height)?,"certifiedInteriorDeckJointCubeSideMetres":0.5,"detailedOpaqueCabinPointMetres":floats(centre)?,"nativeOpaqueCabinPointMetres":floats(anchor.clone())?}),
    )
}
