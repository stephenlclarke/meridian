//! The visible native rendering stays distinct from the collision surface.
//! Only the latter is used as the low-resolution mesh in Studio.
use super::*;

fn metres(m: &mut Value, ratio: f64) -> Result<()> {
    for v in m["vertices"].as_array_mut().ok_or("no vertices")? {
        *v = json!(point(v)?.map(|x| x * ratio));
    }
    Ok(())
}
pub(super) fn normalise(
    key: &str,
    p: &Value,
    resource: &mut Value,
    candidate: &mut Value,
    scale: f64,
) -> Result<()> {
    if p["visibleVertices"] != array(&resource["nativeDesign"]["vertices"])?.len() {
        return Err("wrong visible vertex count".into());
    }
    for name in ["design", "nativeDesign"] {
        metres(&mut resource[name], scale)?;
    }
    if p["candidate"] == "GENERATED-COLLISION.json" {
        if candidate["id"] != key.to_uppercase() {
            return Err("wrong candidate id".into());
        }
        metres(&mut candidate["nativeCandidate"], scale)?;
    } else {
        let ratio = &p["ratio"];
        if candidate["coordinateUnits"] != "metres"
            || candidate["calibration"] != format!("{}/{}", ratio[0], ratio[1])
            || candidate["catalogueID"] != key.to_uppercase()
        {
            return Err("collision archive calibration mismatch".into());
        }
        candidate["nativeCandidate"] = candidate["nativeDesign"].take();
    }
    Ok(())
}

impl Pack<'_> {
    pub(super) fn collision(&self) -> bool {
        self.policy.get("visibleVertices").is_some()
    }
    pub(super) fn inspection(
        &self,
        mut items: Vec<(String, Vec<u8>)>,
        mut package: Value,
        groups: usize,
    ) -> Result<Outputs> {
        let faces = &self.policy["faces"];
        let name = string(&self.policy["candidate"])?;
        let generated = name == "GENERATED-COLLISION.json";
        let units = if generated { "relative" } else { "metres" };
        let label = if generated {
            "generatedInspectionCollision"
        } else {
            "separatelyArchivedCollision"
        };
        let pin = |file: &str, mut row: Value| -> Result<Value> {
            let data = fs::read(self.base.join(file))?;
            row["bytes"] = json!(data.len());
            row["sha256"] = json!(sha(&data));
            Ok(row)
        };
        let mut description = json!({"artifact":name,"triangleCount":faces[2],"triangleLimit":512,"coordinateUnits":units});
        let mut manifest = json!({"id":self.key.to_uppercase(),"originalScaleRatio":self.policy["ratio"],"archivedDetailedFaces":faces[0],"archivedVisibleNativeFaces":faces[1],(format!("{label}Faces")):faces[2],"collisionUnits":units,"collisionSupportGroups":groups});
        if self.key == "sh063" {
            description["generatorReproduction"] = json!("mismatch");
            manifest["generatorReproduction"] = json!("mismatch");
        } else {
            description["artifactRole"] = json!(if generated {
                "generated collision inspection"
            } else {
                "frozen collision inspection"
            });
        }
        package["metresPerUnit"] = json!(1);
        package["provenance"] = json!({"sourceId":self.key.to_uppercase(),"revision":self.policy["revision"],
            "frozenResource":pin("resource.toml",json!({}))?,
            "frozenVisibleNative":pin("native-export.json",json!({"artifact":"native-export.json","triangleCount":faces[1]}))?,
            (label):pin(name,description)?,"derivedHashes":pins(&items),"originalScaleRatio":self.policy["ratio"],
            "engineeringReference":self.finite["emptyDryReference"]["id"],"scope":"offline collision catalogue inspection"});
        items.push((
            string(&self.policy["studio"])?.into(),
            encode_line(&package)?,
        ));
        manifest["outputs"] = pins(&items);
        items.push(("SOURCE-GEOMETRY.json".into(), encode_line(&manifest)?));
        Ok(items.into_iter().collect())
    }
}
