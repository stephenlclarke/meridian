use super::*;

impl Ship {
    fn scale(&self) -> f64 {
        self.spec.scale[0] as f64 / self.spec.scale[1] as f64
    }
    pub(super) fn visuals(&self) -> Result<()> {
        let source = self.source()?;
        verify_visuals(&self.assets, &source, &self.spec.magic, self.scale())
    }
}
pub(crate) fn verify_visuals(assets: &Path, source: &Value, magic: &str, scale: f64) -> Result<()> {
    for (lod, name) in [
        ("design", "visual.bin"),
        ("nativeDesign", "native-visual.bin"),
    ] {
        let raw = read(&assets.join(name))?;
        let m = &source[lod];
        let faces = array(&m["faces"])?;
        let corners = faces.len() * 3;
        assert_eq!(raw.len(), 16 + 56 * corners);
        assert_eq!(&raw[..8], magic.as_bytes());
        assert_eq!(raw[8..12], u32::try_from(corners)?.to_le_bytes());
        assert_eq!(raw[12..16], 56u32.to_le_bytes());
        assert_eq!(array(&m["faceMaterials"])?.len(), faces.len());
        assert_eq!(array(&m["faceTextures"])?.len(), faces.len());
        let mut records = raw[16..].as_chunks::<56>().0.iter();
        for (i, face) in faces.iter().enumerate() {
            let texture = &m["faceTextures"][i];
            let material = &m["materials"][index(&m["faceMaterials"][i])?];
            let rgba = index(&material["colour"])?;
            let slot = texture["texture"].as_i64().ok_or("missing texture slot")? as u32;
            let lit = u32::from(
                material["emissive"]
                    .as_bool()
                    .ok_or("missing emissive flag")?,
            );
            let blank = magic == "HARRVIZ1" && slot == u32::MAX;
            assert_eq!(array(&texture["uv"])?.len(), if blank { 0 } else { 3 });
            assert_eq!(array(face)?.len(), 3);
            for j in 0..3 {
                let record = records.next().ok_or("missing vertex")?;
                let vertex = &m["vertices"][index(&face[j])?];
                let uv = &texture["uv"][j];
                let word = |i: usize| &record[i * 4..i * 4 + 4];
                for k in 0..3 {
                    assert_eq!(word(k), ((num(&vertex[k])? * scale) as f32).to_le_bytes());
                }
                for (k, shift) in [24, 16, 8, 0].into_iter().enumerate() {
                    assert_eq!(
                        word(k + 6),
                        (((rgba >> shift) & 255) as f32 / 255.).to_le_bytes()
                    );
                }
                for k in 0..2 {
                    assert_eq!(
                        word(k + 10),
                        (if blank { 0.0 } else { num(&uv[k])? as f32 }).to_le_bytes()
                    );
                }
                assert_eq!(word(12), slot.to_le_bytes());
                assert_eq!(word(13), lit.to_le_bytes());
            }
        }
        assert!(records.next().is_none());
    }
    Ok(())
}

impl Ship {
    pub(super) fn studio(&self) -> Result<()> {
        let studio = self.record(&self.spec.studio)?;
        let source = self.source()?;
        let native = if self.spec.parts.is_some() {
            self.candidate()?["nativeCandidate"].take()
        } else {
            source["nativeDesign"].clone()
        };
        let mut groups = BTreeSet::new();
        let scale = num(&studio["metresPerUnit"])?;
        let units = if matches!(self.id, "sh067" | "sh076") {
            self.scale()
        } else {
            1.
        };
        assert_eq!(scale, units);
        for (label, m) in [("detail", &source["design"]), ("native", &native)] {
            let delivered = &studio[label];
            let ids = array(&delivered["groups"])?;
            let vertices = array(&delivered["vertices"])?;
            assert_eq!(ids.len(), vertices.len());
            for id in ids {
                groups.insert(index(id)?);
            }
            let triangles = array(&delivered["triangles"])?;
            let faces = array(&m["faces"])?;
            assert_eq!(faces.len(), triangles.len());
            if self.spec.parts.is_none() && !matches!(self.id, "sh091" | "sh130" | "sh147") {
                assert_eq!(&delivered["triangles"], &m["faces"]);
                assert_eq!(vertices.len(), array(&m["vertices"])?.len());
            }
            for (issued, original) in triangles.iter().zip(faces) {
                assert_eq!(array(issued)?.len(), 3);
                for corner in 0..3 {
                    let v = &vertices[index(&issued[corner])?];
                    let p = &m["vertices"][index(&original[corner])?];
                    for axis in 0..3 {
                        assert_eq!(
                            num(&v[axis])?,
                            num(&p[axis])? * (self.scale() / units),
                            "{label} axis {axis}"
                        );
                    }
                }
            }
        }
        assert_eq!(groups, (0..self.spec.groups).collect());
        let finite = json_file(&self.assets.join("finite-dry-source.json"))?;
        let dry = &finite["emptyDryReference"];
        let eng = &studio["engineering"];
        assert_eq!(num(&eng["massKg"])?, self.spec.mass);
        assert_eq!(eng["massKg"], dry["massKg"]);
        assert_eq!(eng["centerOfMass"], dry["centreMetres"]);
        let inertia = array(&eng["inertia"])?
            .iter()
            .map(array)
            .collect::<Result<Vec<_>>>()?;
        assert_eq!(
            inertia.into_iter().flatten().collect::<Vec<_>>(),
            array(&dry["inertiaAboutCentreOfMassKgM2"])?
                .iter()
                .collect::<Vec<_>>()
        );
        if self.spec.parts.is_none() {
            assert_eq!(studio["provenance"]["engineeringReference"], dry["id"]);
        }
        assert_eq!(array(&studio["clearances"])?.len(), self.spec.routes);
        if self.spec.signed {
            let criteria = self.record("CRITERIA.json")?;
            let signed = &criteria["hullStudio"]["signedInstalledExport"];
            let role = if self.spec.parts.is_some() {
                assert_eq!(criteria["faces"]["archivedNative"], self.spec.faces[1]);
                "derived native inspection candidate"
            } else {
                "original native visible"
            };
            assert_eq!(signed["triangleRoles"]["native"], role);
            assert_eq!(signed["nativeTriangles"], array(&native["faces"])?.len());
        }
        Ok(())
    }
}
