//! Bounded ZIP32 validation. Never ask the platform extractor to interpret unverified names.
use super::*;
use unicode_normalization::UnicodeNormalization;
pub fn u16le(data: &[u8], i: usize) -> Result<usize> {
    Ok(u16::from_le_bytes(data.get(i..i + 2).ok_or("short field")?.try_into()?) as usize)
}
pub fn u32le(data: &[u8], i: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(data.get(i..i + 4).ok_or("short field")?.try_into()?) as usize)
}
fn fold(s: &str) -> String {
    s.nfkc()
        .flat_map(char::to_lowercase)
        .collect::<String>()
        .replace('ß', "ss")
        .replace('ς', "σ")
}
pub fn safe(name: &str) -> Result<()> {
    require(
        !name.contains(['\\', ':'])
            && !name.chars().any(char::is_control)
            && name.split('/').all(|s| !matches!(s, "" | "." | "..")),
        "unsafe member name",
    )
}
pub(super) fn public(name: &str) -> bool {
    let mut parts = name.split('/').map(|s| s.strip_prefix("._").unwrap_or(s));
    let last = parts
        .next_back()
        .unwrap_or_default()
        .trim_end_matches([' ', '.']);
    !parts.any(|p| p == "saves" || p.starts_with("saves-"))
        && !last.ends_with(".meridian")
        && !last.ends_with(".profraw")
        && !last.contains(".meridian.")
        && !matches!(last, "session.lock" | "medusa-preview.lock")
        && !(last.starts_with(".save-") && last.ends_with(".pending"))
}
pub struct Member {
    pub mode: usize,
    pub kind: &'static str,
    pub bytes: Vec<u8>,
}
pub type Members = BTreeMap<String, Member>;
pub fn file<'a>(m: &'a Members, name: &str) -> Result<&'a [u8]> {
    m.get(name)
        .filter(|x| x.kind == "file" && !x.bytes.is_empty())
        .map(|x| x.bytes.as_slice())
        .ok_or_else(|| format!("missing release member {name}").into())
}
pub fn inventory(m: &Members, name: &str) -> Result<Value> {
    let b = file(m, name)?;
    require(b.len() <= LIMIT, "oversized notice inventory")?;
    parse(b)
}
fn extra(mut data: &[u8]) -> Result<()> {
    while !data.is_empty() {
        require(
            !matches!(u16le(data, 0)?, 1 | 0x7075 | 0x9901),
            "unsupported ZIP extension",
        )?;
        data = data
            .get(4 + u16le(data, 2)?..)
            .ok_or("short ZIP extension")?;
    }
    Ok(())
}
fn expand(compressed: &[u8], method: usize, size: usize) -> Result<Vec<u8>> {
    let mut b = vec![];
    match method {
        0 => {
            require(compressed.len() == size, "invalid stored size")?;
            b.extend_from_slice(compressed)
        }
        8 => {
            let mut d = flate2::read::DeflateDecoder::new(compressed);
            d.by_ref().take(size as u64 + 1).read_to_end(&mut b)?;
            require(
                d.total_in() == compressed.len() as u64,
                "extra compressed data",
            )?
        }
        _ => return Err("unsupported ZIP method".into()),
    }
    require(b.len() == size, "invalid expanded size")?;
    Ok(b)
}
#[derive(Default)]
struct Paths {
    spellings: BTreeMap<String, String>,
    entries: BTreeSet<String>,
    sidecars: BTreeSet<String>,
    files: BTreeSet<String>,
    dirs: BTreeSet<String>,
}
impl Paths {
    fn add(&mut self, name: &str, is_dir: bool, win: bool) -> Result<()> {
        safe(name)?;
        let key = fold(name);
        require(
            self.entries.insert(key.clone()) && (is_dir || public(&key)),
            "duplicate or private release member",
        )?;
        let mut prefix = String::new();
        for c in name.split('/') {
            if win {
                require(windows::component(c), "invalid Windows path component")?
            }
            if !prefix.is_empty() {
                prefix.push('/')
            }
            prefix.push_str(c);
            let id = fold(&prefix);
            if prefix != name || is_dir {
                require(!self.files.contains(&id), "file used as parent")?;
                self.dirs.insert(id.clone());
            } else {
                require(!self.dirs.contains(&id), "directory overwritten by file")?;
                self.files.insert(id.clone());
            }
            require(
                self.spellings.entry(id).or_insert_with(|| prefix.clone()) == &prefix,
                "path spelling conflict",
            )?;
        }
        if !win && !is_dir {
            let payload = name.strip_prefix("__MACOSX/").unwrap_or(name);
            let (base, leaf) = payload.rsplit_once('/').unwrap_or(("", payload));
            if name != payload || leaf.starts_with("._") {
                let leaf = leaf
                    .strip_prefix("._")
                    .filter(|s| !s.is_empty())
                    .ok_or("invalid AppleDouble name")?;
                let target = if base.is_empty() {
                    leaf.to_owned()
                } else {
                    format!("{base}/{leaf}")
                };
                require(self.sidecars.insert(target), "ambiguous AppleDouble")?;
            }
        }
        Ok(())
    }
}
pub fn decode(raw: &[u8], win: bool, frozen: bool) -> Result<Members> {
    let end = raw.len().checked_sub(22).ok_or("short ZIP")?;
    let e = &raw[end..];
    let count = u16le(e, 10)?;
    let start = u32le(e, 16)?;
    require(
        e.starts_with(b"PK\x05\x06")
            && u32le(e, 4)? == 0
            && u16le(e, 8)? == count
            && u16le(e, 20)? == 0
            && (1..=20000).contains(&count)
            && start + u32le(e, 12)? == end,
        "invalid ZIP directory",
    )?;
    let mut cd = &raw[start..end];
    let mut paths = Paths::default();
    let mut members = BTreeMap::new();
    let mut total = 0;
    let mut spans = vec![];
    for _ in 0..count {
        let flags = u16le(cd, 8)?;
        let method = u16le(cd, 10)?;
        let crc = u32le(cd, 16)?;
        let compressed = u32le(cd, 20)?;
        let size = u32le(cd, 24)?;
        let len = u16le(cd, 28)?;
        let ext = u16le(cd, 30)?;
        let comment = u16le(cd, 32)?;
        let attr = u32le(cd, 38)?;
        let off = u32le(cd, 42)?;
        total += size;
        require(
            cd.starts_with(b"PK\x01\x02")
                && flags & !0x80e == 0
                && u16le(cd, 34)? == 0
                && total <= 2 << 30
                && size <= 512 << 20
                && cd.len() >= 46 + len + ext + comment,
            "invalid or excessive ZIP record",
        )?;
        let name = std::str::from_utf8(&cd[46..46 + len])?;
        extra(&cd[46 + len..46 + len + ext])?;
        cd = &cd[46 + len + ext + comment..];
        let dir = name.ends_with('/');
        let mode = attr >> 16;
        let kind = match (dir, mode & 0o170000) {
            (true, 0 | 0o040000) if size == 0 => "directory",
            (false, 0 | 0o100000) if !win || attr & 16 == 0 => "file",
            (false, 0o120000) if frozen && !win => "symlink",
            _ => return Err(format!("invalid member type {name}").into()),
        };
        paths.add(name.strip_suffix('/').unwrap_or(name), dir, win)?;
        let local = raw.get(off..start).ok_or("bad ZIP offset")?;
        let at = 30 + len + u16le(local, 28)?;
        require(
            local.starts_with(b"PK\x03\x04")
                && u16le(local, 6)? == flags
                && u16le(local, 8)? == method
                && u16le(local, 26)? == len
                && local.get(30..30 + len) == Some(name.as_bytes())
                && at + compressed <= local.len(),
            "local ZIP record differs",
        )?;
        extra(&local[30 + len..at])?;
        let mut end = at + compressed;
        let descriptor = if flags & 8 == 0 {
            &local[14..]
        } else {
            if local[end..].starts_with(b"PK\x07\x08") {
                end += 4
            }
            end += 12;
            local.get(end - 12..end).ok_or("short descriptor")?
        };
        require(
            (
                u32le(descriptor, 0)?,
                u32le(descriptor, 4)?,
                u32le(descriptor, 8)?,
            ) == (crc, compressed, size),
            "inconsistent ZIP size or checksum",
        )?;
        spans.push((off, off + end));
        let bytes = expand(&local[at..at + compressed], method, size)?;
        require(crc32fast::hash(&bytes) as usize == crc, "ZIP CRC mismatch")?;
        members.insert(name.to_owned(), Member { mode, kind, bytes });
    }
    spans.sort_unstable();
    require(
        cd.is_empty()
            && spans[0].0 == 0
            && spans[count - 1].1 == start
            && spans.windows(2).all(|w| w[0].1 == w[1].0),
        "ambiguous ZIP record offsets",
    )?;
    for p in paths.sidecars {
        require(
            paths.spellings.get(&fold(&p)) == Some(&p),
            "orphaned AppleDouble",
        )?
    }
    Ok(members)
}
