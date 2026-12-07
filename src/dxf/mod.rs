//! DXF flat patterns from the exact-geometry view: one file per distinct
//! sheet blank, with the outline and holes on the CUT layer and the
//! kernel's bend lines on the BEND layer. The openings of milled pockets,
//! blind holes and countersinks are on MILL (milled from the outer skin,
//! the side the file shows) or MILL_BACK (from the inner skin); they are
//! not cut, but a countersunk through hole's bore is. The ENGRAVE layer
//! holds a part's `engrave` marking in single strokes, clear of cuts and
//! bends ([`engrave`]); without one it stays empty. No TEXT entity is ever
//! written, so nothing in the file can be mistaken for a cut. Each bend's angle, direction and inside
//! radius come back in the result's `bends`, for a job sheet.
//!
//! The view must be flat (`exactGeometry(json, false)`): every zone a
//! plane on the blank, and each solid listing its `bends`. A folded solid,
//! a bar or a mesh has no flat pattern and is reported under `skipped`,
//! never written wrong.

use std::collections::HashMap;

use crate::view::{BendDirection, Pose, View};

pub mod blank;
pub mod engrave;
pub mod writer;

/// One DXF file: the blank that `part_ids` share.
#[derive(Clone, Debug)]
pub struct DxfFile {
    /// The first part's id, for the file name.
    pub name: String,
    pub part_ids: Vec<String>,
    /// The blank's bends, in the order of their lines in the file.
    pub bends: Vec<BendInfo>,
    /// The blank's mills, in the order of their outlines in the file.
    pub mills: Vec<MillInfo>,
    /// The marking was written on the ENGRAVE layer.
    pub engraved: bool,
    /// The proposed bend sequence, for a blank with bends.
    pub bend_plan: Option<crate::bending::BendPlan>,
    pub dxf: String,
}

/// What the drawing does not say about a bend line.
#[derive(Clone, Debug)]
pub struct BendInfo {
    pub id: String,
    pub angle_deg: f64,
    pub direction: BendDirection,
    pub inside_radius: f64,
}

/// What the drawing does not say about a mill opening.
#[derive(Clone, Debug)]
pub struct MillInfo {
    pub id: String,
    /// `outer` or `inner`: the skin the tool enters.
    pub entry: &'static str,
    pub through: bool,
    pub depth: f64,
    /// Included angle and diameter of a countersink.
    pub countersink: Option<(f64, f64)>,
}

#[derive(Clone, Debug)]
pub struct Skipped {
    pub id: String,
    pub message: String,
}

#[derive(Clone, Debug, Default)]
pub struct DxfExport {
    pub files: Vec<DxfFile>,
    pub skipped: Vec<Skipped>,
}

impl DxfExport {
    /// `{ "ok": true, "files": [{ name, partIds, quantity, bends: [{ id,
    /// angleDeg, direction, insideRadius }], mills: [{ id, entry, through,
    /// depth, countersink?: { angleDeg, diameter } }], dxf }], "skipped":
    /// [{ id, message }] }`.
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "ok": true,
            "files": self.files.iter().map(|f| serde_json::json!({
                "name": f.name,
                "partIds": f.part_ids,
                "quantity": f.part_ids.len(),
                "bends": f.bends.iter().map(|b| serde_json::json!({
                    "id": b.id,
                    "angleDeg": b.angle_deg,
                    "direction": b.direction.label().to_lowercase(),
                    "insideRadius": b.inside_radius,
                })).collect::<Vec<_>>(),
                "mills": f.mills.iter().map(|m| {
                    let mut v = serde_json::json!({
                        "id": m.id,
                        "entry": m.entry,
                        "through": m.through,
                        "depth": m.depth,
                    });
                    if let Some((angle, diameter)) = m.countersink {
                        v["countersink"] =
                            serde_json::json!({ "angleDeg": angle, "diameter": diameter });
                    }
                    v
                }).collect::<Vec<_>>(),
                "engraved": f.engraved,
                "bendPlan": f.bend_plan.as_ref().map(|p| p.to_json()),
                "dxf": f.dxf,
            })).collect::<Vec<_>>(),
            "skipped": self.skipped.iter().map(|s| serde_json::json!({
                "id": s.id, "message": s.message,
            })).collect::<Vec<_>>(),
        })
    }
}

/// The flat patterns of every sheet part in `view`. Parts that share a
/// solid and a pose kind (mirrored or not, same scale) share one file;
/// its `part_ids` say how many to cut.
pub fn write_dxf(view: &View) -> Result<DxfExport, String> {
    if view.units != "mm" {
        return Err(format!("view units are {}, only mm is written", view.units));
    }
    if view.solids.is_empty() {
        return Err("view has no solids".into());
    }
    let parts: Vec<(String, String, bool, f64, Option<String>, f64)> = if view.parts.is_empty() {
        view.solids
            .iter()
            .map(|s| (s.id.clone(), s.id.clone(), false, 1.0, None, 0.0))
            .collect()
    } else {
        let mut v = Vec::with_capacity(view.parts.len());
        for p in &view.parts {
            // A bought part is ordered, not cut.
            if p.bought {
                continue;
            }
            let (mirror, scale) = match p.pose() {
                Pose::Rotation => (false, 1.0),
                Pose::Similar { scale, det } => (det < 0.0, scale),
                Pose::Other => {
                    return Err(format!(
                        "part {}: matrix must be a rotation, a mirror image or a uniform scale",
                        p.id
                    ))
                }
            };
            v.push((
                p.id.clone(),
                p.solid.clone(),
                mirror,
                scale,
                p.engrave.clone(),
                p.thickness * scale,
            ));
        }
        v
    };

    let mut out = DxfExport::default();
    let mut by_blank: HashMap<(String, bool, i64), usize> = HashMap::new();
    let brake = view.press_brake.clone().unwrap_or_default();
    for (id, solid_id, mirror, scale, marking, thickness) in parts {
        let key = (solid_id.clone(), mirror, (scale * 1e9).round() as i64);
        if let Some(&i) = by_blank.get(&key) {
            out.files[i].part_ids.push(id);
            continue;
        }
        let Some(solid) = view.solids.iter().find(|s| s.id == solid_id) else {
            return Err(format!("part {id} points at unknown solid {solid_id}"));
        };
        match blank::flat_blank(solid, mirror, scale) {
            Ok(blank) => {
                let marks = marking
                    .as_deref()
                    .map(|text| engrave::place(&blank, text))
                    .unwrap_or_default();
                let dxf = writer::write(&blank, &marks);
                by_blank.insert(key, out.files.len());
                out.files.push(DxfFile {
                    name: id.clone(),
                    part_ids: vec![id],
                    bends: blank
                        .bends
                        .iter()
                        .map(|b| BendInfo {
                            id: b.id.clone(),
                            angle_deg: b.angle_deg,
                            direction: b.direction,
                            inside_radius: b.inside_radius,
                        })
                        .collect(),
                    mills: blank
                        .mills
                        .iter()
                        .map(|m| MillInfo {
                            id: m.id.clone(),
                            entry: if m.inner { "inner" } else { "outer" },
                            through: m.through,
                            depth: m.depth,
                            countersink: m.countersink,
                        })
                        .collect(),
                    engraved: !marks.is_empty(),
                    bend_plan: crate::bending::plan(&blank, thickness, &brake),
                    dxf,
                });
            }
            Err(message) => out.skipped.push(Skipped {
                id,
                message: format!("no flat pattern: {message}"),
            }),
        }
    }
    Ok(out)
}

/// [`write_dxf`] from the view's JSON text.
pub fn write_dxf_json(view_json: &str) -> Result<DxfExport, String> {
    let view: View = serde_json::from_str(view_json).map_err(|e| format!("view: {e}"))?;
    write_dxf(&view)
}

#[cfg(test)]
mod tests;
