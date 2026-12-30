use super::*;
use flate2::read::ZlibDecoder;
pub(super) const W: usize = 1864;
pub(super) const H: usize = 360;
pub(super) const PLANES: [&str; 3] = ["silhouette", "glazing", "emitter"];
pub(super) const POSES: [&str; 4] = ["front", "oblique", "upper", "aft"];
pub(super) fn masks() -> Result<Value> {
    Ok(serde_json::from_str(include_str!(
        "../../../../fixtures/sable-gazelle-styled-masks.json"
    ))?)
}
pub(super) fn decode(v: &Value) -> Result<Vec<u8>> {
    const ALPHABET: &[u8] =
        b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz!#$%&()*+-;<=>?@^_`{|}~";
    let mut packed = Vec::new();
    for chunk in string(v)?.as_bytes().chunks(5) {
        if chunk.len() == 1 {
            return Err("short mask group".into());
        }
        let mut word = 0u64;
        for i in 0..5 {
            let digit = if i < chunk.len() {
                ALPHABET
                    .iter()
                    .position(|&x| x == chunk[i])
                    .ok_or("invalid mask digit")?
            } else {
                84
            };
            word = word * 85 + digit as u64;
        }
        packed.extend_from_slice(&u32::try_from(word)?.to_be_bytes()[..chunk.len() - 1]);
    }
    let mut mask = vec![];
    ZlibDecoder::new(&packed[..])
        .take((W * H / 8 + 1) as u64)
        .read_to_end(&mut mask)?;
    if mask.len() != W * H / 8 {
        return Err("wrong mask length".into());
    }
    Ok(mask)
}
fn overlap(reference: &Value, points: &[usize], minimum: u32) -> Result<bool> {
    let original = decode(reference)?;
    let mut actual = vec![0u8; original.len()];
    for &p in points {
        actual[p / 8] |= 1 << (p % 8)
    }
    let mut intersection = 0;
    let mut union = 0;
    for (a, b) in actual.into_iter().zip(original) {
        intersection += (a & b).count_ones();
        union += (a | b).count_ones()
    }
    Ok(intersection * 100 >= union * minimum)
}
pub(super) fn verify(dir: &Path, id: &str, seen: &mut BTreeSet<String>) -> Result<[usize; 2]> {
    let refs: Value = serde_json::from_str(include_str!("poses.json"))?;
    let masks = masks()?;
    let rows = receipt(
        &dir.join(format!("{id}-styled-visible.tsv")),
        "pose\tstyled_glazing_pixels\tstyled_emitter_pixels",
        4,
    )?;
    let mut total = [0; 2];
    for (pose, row) in POSES.into_iter().zip(rows) {
        let ppm = fs::read(dir.join(format!("{id}-{pose}-styled-solid.ppm")))?;
        let image = pixels(&ppm, W, H)?;
        if !seen.insert(sha(image.as_flattened())) {
            return Err("duplicated whole-hull pose".into());
        }
        let reference = &refs[id][pose];
        let planes = &masks["poses"][id][pose];
        let mut points: [Vec<usize>; 3] = Default::default();
        let mut bounds = [W, H, 0, 0];
        for (i, &pixel) in image.iter().enumerate() {
            if pixel == [0; 3] {
                continue;
            }
            points[0].push(i);
            let (x, y) = (i % W, i / W);
            bounds = [
                bounds[0].min(x),
                bounds[1].min(y),
                bounds[2].max(x),
                bounds[3].max(y),
            ];
            if let Some(j) = STYLED.iter().position(|c| *c == pixel) {
                points[j + 1].push(i)
            }
        }
        if row != format!("{pose}\t{}\t{}", points[1].len(), points[2].len()) {
            return Err("whole-hull receipt mismatch".into());
        }
        for j in 0..2 {
            let n = points[j + 1].len();
            total[j] += n;
            let expected = index(&reference["counts"][j])?;
            if n.abs_diff(expected) > 4.max(expected / 5) {
                return Err("archived colour profile changed".into());
            }
            let centre = &reference["centres"][j];
            if centre.is_null() {
                continue;
            }
            let x = points[j + 1].iter().map(|p| p % W).sum::<usize>();
            let y = points[j + 1].iter().map(|p| p / W).sum::<usize>();
            if n == 0
                || x.abs_diff(index(&centre[0])? * n) > 6 * n
                || y.abs_diff(index(&centre[1])? * n) > 6 * n
            {
                return Err("archived pose centre changed".into());
            }
        }
        let area = index(&reference["area"])?;
        if points[0].len().abs_diff(area) > area / 5 {
            return Err("silhouette coverage changed".into());
        }
        for (i, b) in bounds.into_iter().enumerate() {
            if b.abs_diff(index(&reference["bounds"][i])?) > 6 {
                return Err("silhouette bounds changed".into());
            }
        }
        for (i, plane) in PLANES.into_iter().enumerate() {
            if i > 0 && reference["centres"][i - 1].is_null() {
                continue;
            }
            if !overlap(&planes[plane], &points[i], if i == 0 { 90 } else { 65 })? {
                return Err(format!("{plane} occupancy changed").into());
            }
        }
    }
    if total.iter().any(|n| *n < 33) {
        return Err("missing visible materials".into());
    }
    Ok(total)
}
