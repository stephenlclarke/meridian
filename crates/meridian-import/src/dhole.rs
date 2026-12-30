//! Use the shared station encoders on the pinned Mamanar utility.
use crate::{ImportError, Result, encode, local::Repository, sha256, source};
use std::{fs, path::Path};
const REV: &str = "19a177e66093716928947f7246e0b664e4a6ad07";
const PATH: &str = "Sources/L337Core/Resources/Ships/SH102.toml";
const HASH: &str = "5fb83e357b6ea2b4134b77950f678d87aa4a5decf27689f5cf49f4e47db52bbe";
fn encode_dhole(raw: &[u8]) -> Result<[(&'static str, Vec<u8>); 3]> {
    if sha256(raw) != HASH {
        return Err(ImportError::Identity("changed SH102 source"));
    }
    let data = source::parse_document(raw)?;
    #[derive(serde::Deserialize)]
    struct Kind {
        catalogue: Catalogue,
    }
    #[derive(serde::Deserialize)]
    struct Catalogue {
        #[serde(rename = "objectKind")]
        kind: String,
    }
    let kind: Kind =
        toml_edit::de::from_slice(raw).map_err(|e| ImportError::Decode(e.to_string()))?;
    if data.id != "SH102" || data.name != "Dhole Haven" || kind.catalogue.kind != "station" {
        return Err(ImportError::Identity("expected Dhole Haven"));
    }
    let port = data
        .docking
        .ok_or(ImportError::Geometry("missing station entrance"))?;
    let files = [
        ("sh102.mesh", encode::display(&data.design)?),
        ("sh102.physics", encode::physical(&data.native_design)?),
        ("sh102.port", encode::port(&port)?),
    ];
    for ((name, data), hash) in files.iter().zip([
        "f96a9bfe515908ca49d058a1ec49377df222d613ef7e606e1978c71559e6b041",
        "b9624d653be6925a56a86d51383c19921e4ca4865c349c7155e4da435390796b",
        "71dcc4e36655cbcbafc14673baec007e108400b15483cfb83d1a0506a8cd383d",
    ]) {
        if sha256(data) != hash {
            return Err(ImportError::Mismatch(name.to_string()));
        }
    }
    Ok(files)
}
pub fn import_dhole(repository: Option<&Path>, destination: &Path, check: bool) -> Result<()> {
    let git = repository
        .map(|p| {
            Repository::open(p)
                .and_then(|db| db.blob(REV, PATH))
                .map_err(|e| ImportError::io("read original station", p, e))
        })
        .transpose()?;
    let files = encode_dhole(
        git.as_deref()
            .unwrap_or(include_bytes!("../../../assets/fleet/sh102/resource.toml")),
    )?;
    if check {
        let dir = destination
            .canonicalize()
            .map_err(|e| ImportError::io("resolve", destination, e))?;
        if std::path::absolute(destination)
            .map_err(|e| ImportError::io("resolve", destination, e))?
            != dir
            && !cfg!(windows)
        {
            return Err(ImportError::Identity("station directory redirects"));
        }
        for (name, expected) in files {
            let path = dir.join(name);
            if path.is_symlink()
                || fs::read(&path).map_err(|e| ImportError::io("read", &path, e))? != expected
            {
                return Err(ImportError::Mismatch(name.to_owned()));
            }
        }
    } else {
        fs::create_dir(destination)
            .map_err(|e| ImportError::io("create station directory", destination, e))?;
        for (name, data) in files {
            crate::output::write_new(&destination.join(name), &data)?;
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_and_rejected_source() -> Result<()> {
        assert!(encode_dhole(b"unselected").is_err());
        import_dhole(
            None,
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/legacy")
                .canonicalize()
                .map_err(|e| ImportError::Git(e.to_string()))?,
            true,
        )
    }
}
