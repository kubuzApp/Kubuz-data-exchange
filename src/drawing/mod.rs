//! ISO detail drawings from the exact-geometry view, as one PDF/A-2b
//! dossier: a sheet per distinct flat blank (ISO 5457 sheet, ISO 7200
//! title block, ISO 128-2 lines, ISO 129-1 running dimensions, ISO 3098
//! lettering), with bookmarks and page labels by position number.
//!
//! The view must be flat, as for [`crate::dxf`]; parts that have no flat
//! pattern are reported under `skipped`. Folded views and bars come in a
//! later phase.
//!
//! Besides the PDF the export describes every sheet: its scale, where the
//! blank sits, and every dimension with the features it came from, so an
//! outside judge can rebuild the part from the drawing alone.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::dxf::{blank, Skipped};
use crate::pdf::{Doc, DocInfo};
use crate::view::{Pose, View, P3};

pub mod approval;
pub mod arrangement;
pub mod assembly;
pub mod balloons;
pub mod bar;
pub mod bays;
pub mod congruent;
pub mod customer_dims;
pub mod dims;
pub mod exploded;
pub mod features;
pub mod flat;
pub mod folded;
pub mod iso;
pub mod lists;
pub mod logo;
pub mod pattern;
pub mod project;
pub mod revolved;
pub mod running;
pub mod section;
pub mod setout;
pub mod sheet;
pub mod stair;
pub mod text;

pub use flat::SheetReport;

/// What the CPQ knows and the drawings do not: who owns them, who made
/// and approved them, the date, the order. Every field has a default so
/// `{}` is a valid meta.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Meta {
    /// Legal owner (ISO 7200): the name in the title block when there is
    /// no logo, and the document's author.
    pub owner: String,
    pub created_by: String,
    pub approved_by: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    pub approved_date: String,
    /// The customer named in the title block.
    pub customer: String,
    /// The owner's address lines under its name in the title block.
    pub address: Vec<String>,
    /// Density in kg/m³ by material name, for the weight in the title
    /// block.
    pub densities: HashMap<String, f64>,
    /// The dossier's title (the configuration or order).
    pub title: String,
    /// Drawing number prefix; each sheet is `<number>-<position>`.
    pub number: String,
    pub revision: String,
    pub status: String,
    /// `nl` (default), `en` or `fr`.
    pub language: String,
    /// The general tolerance note, e.g. `ISO 2768-mK`.
    pub tolerances: String,
    pub logo: Option<logo::Logo>,
    /// `workshop` (default): the production dossier. `approval`: the
    /// drawing a customer signs off with the offer, the general
    /// arrangement and the assembly with its parts list, no lists or part
    /// sheets for the workshop (0.16.0).
    pub profile: String,
    /// The approval drawing's sizes (0.21.0): the product's own
    /// dimensions in the view's frame, in place of the overall sizes, the
    /// runs and the bays on the general arrangement. Empty: those.
    pub dimensions: Vec<customer_dims::CustomerDim>,
    /// The fixings that come with the product (anchors, bolts), named in
    /// the dossier's language: bought, listed on the cover (0.26.0).
    pub fixings: Vec<Fixing>,
    /// What the front matter's title block says of the whole: filled from
    /// the parts, never read from the input.
    #[serde(skip)]
    pub summary: Summary,
}

/// The whole product in the title block of the front matter: one piece,
/// its materials, its weight when every part has one, its overall size.
#[derive(Clone, Debug, Default)]
pub struct Summary {
    pub material: String,
    pub weight: String,
    pub extents: String,
}

impl Meta {
    pub fn is_approval(&self) -> bool {
        self.profile == "approval"
    }
}

impl Default for Meta {
    fn default() -> Self {
        Meta {
            owner: "Kubuz".into(),
            created_by: "Kubuz CPQ".into(),
            approved_by: String::new(),
            date: "2026-01-01".into(),
            approved_date: String::new(),
            customer: String::new(),
            address: Vec::new(),
            densities: HashMap::new(),
            title: String::new(),
            number: String::new(),
            revision: "-".into(),
            status: String::new(),
            language: "nl".into(),
            tolerances: "ISO 2768-mK".into(),
            logo: None,
            profile: "workshop".into(),
            summary: Summary::default(),
            dimensions: Vec::new(),
            fixings: Vec::new(),
        }
    }
}

/// One kind of fixing that comes with the product.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Fixing {
    pub name: String,
    /// Size and grade, e.g. `M10 × 95, A4`.
    pub spec: String,
    pub qty: usize,
    /// Per piece.
    pub kg_each: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct DrawingsExport {
    pub pdf: Vec<u8>,
    pub sheets: Vec<SheetReport>,
    pub skipped: Vec<Skipped>,
    /// The front matter: cover, assembly, parts list, laser list, bend
    /// list, with their pages.
    pub lists: Vec<ListReport>,
    pub assembly: Option<assembly::AssemblyReport>,
    /// Every assembly sheet: the overview first, then a sheet per group
    /// when the assembly is split.
    pub assemblies: Vec<assembly::AssemblyReport>,
    /// The general arrangement: three views with the overall sizes and
    /// the pitch runs.
    pub arrangement: Option<arrangement::ArrangementReport>,
    /// What an app should show beside the dossier, such as a cabinet's
    /// bays guessed from the parts' proportions (`bays-guessed`).
    pub notes: Vec<Note>,
}

/// A remark on the dossier for the app to show: `code` is stable,
/// `message` is English.
///
/// - `bays-guessed`: no part has an `arrangement`, the bays and levels
///   on the general arrangement come from the parts' proportions;
/// - `bays-incomplete`: parts have an `arrangement`, but fewer than two
///   upright lines, so no bays are drawn;
/// - `bays-out-of-range`: a level names a bay the uprights do not make.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Note {
    pub code: String,
    pub message: String,
}

impl DrawingsExport {
    /// `{ "ok": true, "pdf": "<base64>", "sheets": [...], "lists": [...],
    /// "assembly": {...}, "arrangement": {...}, "notes": [...],
    /// "skipped": [...] }`.
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "ok": true,
            "pdf": base64(&self.pdf),
            "sheets": self.sheets,
            "lists": self.lists,
            "assembly": self.assembly,
            "assemblies": self.assemblies,
            "arrangement": self.arrangement,
            "notes": self.notes,
            "skipped": self.skipped.iter().map(|s| serde_json::json!({
                "id": s.id, "message": s.message,
            })).collect::<Vec<_>>(),
        })
    }
}

/// More positions than this on one picture and an assembly of several
/// groups gets a sheet per group.
const MAX_BALLOONS: usize = 14;

/// One section of the dossier's front matter and where it is.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListReport {
    /// `cover`, `assembly`, `arrangement`, `bom`, `laser` or `bend`.
    pub kind: String,
    pub title: String,
    /// First page, 0-based, and how many pages.
    pub page: usize,
    pub pages: usize,
}

/// The dossier of every sheet part in `view`: a cover, the assembly with
/// its parts list, the laser list, the bend list, then a sheet per
/// distinct blank in production order (laser only, then laser and
/// bending, by material and thickness). Parts that share a solid and a
/// pose kind share one sheet; its `partIds` say how many to make.
pub fn write_drawings(view: &View, meta: &Meta) -> Result<DrawingsExport, String> {
    let brake = view.press_brake.clone().unwrap_or_default();
    if view.units != "mm" {
        return Err(format!("view units are {}, only mm is drawn", view.units));
    }
    if view.solids.is_empty() {
        return Err("view has no solids".into());
    }
    let lang = text::Lang::parse(&meta.language)?;
    if meta.date.len() != 10
        || !meta.date.chars().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                c == '-'
            } else {
                c.is_ascii_digit()
            }
        })
    {
        return Err(format!("meta.date {:?} is not YYYY-MM-DD", meta.date));
    }
    // The model's density of a material, where the shop sets none for it.
    let mut own = meta.clone();
    for p in &view.parts {
        if let Some(d) = p.density.filter(|d| *d > 0.0) {
            own.densities.entry(p.material.clone()).or_insert(d);
        }
    }
    let meta = &own;
    struct PartRef {
        id: String,
        name: String,
        group: String,
        group_name: String,
        solid: String,
        mirror: bool,
        scale: f64,
        material: String,
        thickness: f64,
        matrix: [P3; 3],
        position: P3,
        tag: Option<crate::view::Arrangement>,
        formed: Option<crate::view::Formed>,
        neutral: bool,
        bought: bool,
        weight: Option<f64>,
    }
    let parts: Vec<PartRef> = if view.parts.is_empty() {
        view.solids
            .iter()
            .map(|s| PartRef {
                id: s.id.clone(),
                name: s.id.clone(),
                group: String::new(),
                group_name: String::new(),
                solid: s.id.clone(),
                mirror: false,
                scale: 1.0,
                material: String::new(),
                thickness: 0.0,
                matrix: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                position: [0.0; 3],
                tag: None,
                formed: None,
                neutral: false,
                bought: false,
                weight: None,
            })
            .collect()
    } else {
        let mut v = Vec::with_capacity(view.parts.len());
        for p in &view.parts {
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
            if let Some(f) = &p.formed {
                let mut q = p.clone();
                q.matrix = Some(f.matrix);
                if q.pose() == Pose::Other {
                    return Err(format!(
                        "part {}: formed matrix must be a rotation, a mirror image or a uniform scale",
                        p.id
                    ));
                }
            }
            let group = p.group.clone().unwrap_or_default();
            v.push(PartRef {
                id: p.id.clone(),
                name: text::times(
                    &crate::view::name_in(&p.name, lang.code()).unwrap_or_else(|| p.id.clone()),
                ),
                group_name: text::times(
                    &crate::view::name_in(&p.group_name, lang.code())
                        .unwrap_or_else(|| group.clone()),
                ),
                group,
                solid: p.solid.clone(),
                mirror,
                scale,
                material: p.material.clone(),
                thickness: p.thickness * scale,
                matrix: p.rows(),
                position: p.position,
                tag: p.arrangement,
                formed: p.formed.clone(),
                neutral: p.neutral,
                bought: p.bought,
                weight: p.weight,
            });
        }
        v
    };

    // The approval drawing draws a part that only came as a mesh (a
    // bought part, a glTF model) from its planar faces.
    let baked: Vec<Option<crate::view::Solid>> = view
        .solids
        .iter()
        .map(|s| match &s.mesh {
            Some(m) if meta.is_approval() && s.faces.is_empty() => {
                crate::mesh::mesh_to_brep(&s.id, m).ok()
            }
            _ => None,
        })
        .collect();
    // Group the parts by blank, keeping the view's order.
    struct Group {
        part_ids: Vec<String>,
        name: String,
        /// Index into `assemblies`.
        assembly: usize,
        blank: Option<blank::Blank>,
        solid: usize,
        mirror: bool,
        scale: f64,
        /// The part's own pose kind, before a folded part drops it.
        key: (bool, f64),
        material: String,
        thickness: f64,
        placed: Vec<Placed>,
        bought: bool,
        /// kg per piece the view gives.
        weight: Option<f64>,
    }
    /// One part of a group: its placement and layout tag, the part as
    /// made when the view gives it (solid index and pose), and whether
    /// its pose places the neutral plane.
    struct Placed {
        matrix: [P3; 3],
        position: P3,
        tag: Option<crate::view::Arrangement>,
        formed: Option<(usize, [P3; 3], P3)>,
        neutral: bool,
    }
    let mut groups: Vec<Group> = Vec::new();
    // The sub-assemblies in the view's order: key and name.
    let mut assemblies: Vec<(String, String)> = Vec::new();
    let mut matcher = congruent::Matcher::new(&view.solids);
    let mut skipped = Vec::new();
    for p in parts {
        // Groups that carry one name are one sub-assembly to the shop
        // (the lower and the upper half of a row of bars): one sheet.
        let same = |(k, n): &(String, String)| {
            if p.group_name.is_empty() {
                n.is_empty() && *k == p.group
            } else {
                *n == p.group_name
            }
        };
        let assembly = match assemblies.iter().position(same) {
            Some(i) => i,
            None => {
                assemblies.push((p.group.clone(), p.group_name.clone()));
                assemblies.len() - 1
            }
        };
        let formed = match &p.formed {
            Some(f) => match view.solids.iter().position(|s| s.id == f.solid) {
                Some(i) => Some((i, f.matrix, f.position)),
                None => {
                    return Err(format!(
                        "part {} points at unknown formed solid {}",
                        p.id, f.solid
                    ))
                }
            },
            None => None,
        };
        let placed = Placed {
            matrix: p.matrix,
            position: p.position,
            tag: p.tag,
            formed,
            neutral: p.neutral,
        };
        let Some(si) = view.solids.iter().position(|s| s.id == p.solid) else {
            return Err(format!("part {} points at unknown solid {}", p.id, p.solid));
        };
        let mut p = p;
        if p.thickness <= 0.0 && !p.bought {
            if let Some((_, t)) = bar::plate(&view.solids[si]) {
                p.thickness = t * p.scale;
            }
        }
        // A part of the same group that is another's solid turned and
        // moved is that part again: one sheet, its quantity counted.
        let alike = |g: &Group| {
            g.assembly == assembly
                && g.key.0 == p.mirror
                && (g.key.1 - p.scale).abs() < 1e-9
                && g.material == p.material
                && (g.thickness - p.thickness).abs() < 1e-9
                && g.bought == p.bought
        };
        let same = groups
            .iter()
            .position(|g| alike(g) && g.solid == si)
            .map(|i| (i, None))
            .or_else(|| {
                (0..groups.len())
                    .filter(|&i| alike(&groups[i]))
                    .find_map(|i| matcher.fit(groups[i].solid, si).map(|f| (i, Some(f))))
            });
        if let Some((i, fit)) = same {
            let mut placed = placed;
            if let Some(f) = fit {
                // The part is the group's solid turned by r and moved by t,
                // then placed: world = M (r a + t) + p.
                let m = placed.matrix;
                let mut mr = [[0.0; 3]; 3];
                for (r, row) in mr.iter_mut().enumerate() {
                    for (c, x) in row.iter_mut().enumerate() {
                        *x = (0..3).map(|k| m[r][k] * f.r[k][c]).sum();
                    }
                }
                let mt = [0, 1, 2].map(|r| (0..3).map(|k| m[r][k] * f.t[k]).sum::<f64>());
                placed.matrix = mr;
                placed.position = [0, 1, 2].map(|r| mt[r] + placed.position[r]);
            }
            groups[i].part_ids.push(p.id);
            groups[i].placed.push(placed);
            continue;
        }
        let solid = &view.solids[si];
        if p.bought {
            groups.push(Group {
                part_ids: vec![p.id],
                name: p.name,
                assembly,
                blank: None,
                solid: si,
                mirror: false,
                scale: 1.0,
                key: (p.mirror, p.scale),
                material: p.material,
                thickness: p.thickness,
                placed: vec![placed],
                bought: true,
                weight: p.weight,
            });
            continue;
        }
        if solid.mesh.is_none() && folded::is_folded(solid) && bar::plate(solid).is_none() {
            if !meta.is_approval() && (p.mirror || (p.scale - 1.0).abs() > 1e-9) {
                skipped.push(Skipped {
                    id: p.id,
                    message: "a mirrored or scaled folded part is not drawn yet".into(),
                });
                continue;
            }
            // The approval drawing places the solid by its full matrix; the
            // mirror flag only names it "mirror of" in the parts list.
            let (mirror, scale) = if meta.is_approval() {
                (p.mirror, p.scale)
            } else {
                (false, 1.0)
            };
            groups.push(Group {
                part_ids: vec![p.id],
                name: p.name,
                assembly,
                blank: None,
                solid: si,
                mirror,
                scale,
                key: (p.mirror, p.scale),
                material: p.material,
                thickness: p.thickness,
                placed: vec![placed],
                bought: false,
                weight: p.weight,
            });
            continue;
        }
        match blank::flat_blank(solid, p.mirror, p.scale) {
            Ok(b) => {
                groups.push(Group {
                    part_ids: vec![p.id],
                    name: p.name,
                    assembly,
                    blank: Some(b),
                    solid: si,
                    mirror: p.mirror,
                    scale: p.scale,
                    key: (p.mirror, p.scale),
                    material: p.material,
                    thickness: p.thickness,
                    placed: vec![placed],
                    bought: false,
                    weight: p.weight,
                });
            }
            // The approval drawing shows the part as its solid: the
            // customer sees it, only the workshop needs its blank.
            Err(_) if meta.is_approval() => {
                groups.push(Group {
                    part_ids: vec![p.id],
                    name: p.name,
                    assembly,
                    blank: None,
                    solid: si,
                    mirror: p.mirror,
                    scale: p.scale,
                    key: (p.mirror, p.scale),
                    material: p.material,
                    thickness: p.thickness,
                    placed: vec![placed],
                    bought: false,
                    weight: p.weight,
                });
            }
            Err(message) => skipped.push(Skipped {
                id: p.id,
                message: format!("no flat pattern: {message}"),
            }),
        }
    }
    // A part the approval picture cannot show (a mesh that would not bake
    // into faces) keeps its parts-list row and is reported, never dropped silently.
    if meta.is_approval() {
        let faceless = |i: usize| {
            baked[i]
                .as_ref()
                .unwrap_or(&view.solids[i])
                .faces
                .is_empty()
        };
        for g in &groups {
            for (id, pl) in g.part_ids.iter().zip(&g.placed) {
                let blind = match pl.formed {
                    Some((fi, _, _)) => faceless(fi),
                    None => g.blank.is_none() && faceless(g.solid),
                };
                if blind {
                    skipped.push(Skipped {
                        id: id.clone(),
                        message: "in the parts list, not in the picture: no faces to draw".into(),
                    });
                }
            }
        }
    }
    if groups.is_empty() {
        return Err(format!(
            "no part can be drawn ({})",
            skipped
                .iter()
                .map(|s| format!("{}: {}", s.id, s.message))
                .collect::<Vec<_>>()
                .join("; ")
        ));
    }

    // Production order: laser only, then laser and bending, then parts
    // from a folded view; within that by material, thickness and the
    // bend tool, then as the view lists them.
    let route_of = |g: &Group| match &g.blank {
        None if g.bought => lists::Route::Bought,
        None if !flat::metal(&g.material) => lists::Route::Other,
        None if bar::axis(&view.solids[g.solid]).is_some() => lists::Route::Bar,
        None if bar::plate(&view.solids[g.solid]).is_some() => lists::Route::Plate,
        None if bar::solid_round(&view.solids[g.solid]) => lists::Route::Other,
        None if folded::is_folded(&view.solids[g.solid]) => lists::Route::Folded,
        None => lists::Route::Other,
        Some(_) if !flat::metal(&g.material) => lists::Route::Other,
        Some(b) if b.bends.is_empty() => lists::Route::Laser,
        Some(_) => lists::Route::LaserBend,
    };
    let mut order: Vec<usize> = (0..groups.len()).collect();
    order.sort_by(|&a, &b| {
        let (ga, gb) = (&groups[a], &groups[b]);
        let tool = |g: &Group| {
            g.blank
                .as_ref()
                .map(|bl| {
                    bl.bends
                        .iter()
                        .map(|x| x.inside_radius)
                        .fold(f64::INFINITY, f64::min)
                })
                .unwrap_or(f64::INFINITY)
        };
        route_of(ga)
            .cmp(&route_of(gb))
            .then(ga.material.to_lowercase().cmp(&gb.material.to_lowercase()))
            .then(ga.thickness.total_cmp(&gb.thickness))
            .then(tool(ga).total_cmp(&tool(gb)))
            .then(a.cmp(&b))
    });
    // Identical parts of different groups (the balusters of two flights)
    // share a position and a sheet; each group keeps its own row on its
    // group sheet.
    let mut class_of = vec![0usize; groups.len()];
    let mut classes: Vec<Vec<usize>> = Vec::new();
    for &gi in &order {
        let g = &groups[gi];
        let found = (0..classes.len()).find(|&c| {
            let h = &groups[classes[c][0]];
            h.key.0 == g.key.0
                && (h.key.1 - g.key.1).abs() < 1e-9
                && h.material == g.material
                && (h.thickness - g.thickness).abs() < 1e-9
                && h.blank.is_some() == g.blank.is_some()
                && h.bought == g.bought
                && route_of(h) == route_of(g)
                && matcher.fit(h.solid, g.solid).is_some()
        });
        match found {
            Some(c) => {
                class_of[gi] = c;
                classes[c].push(gi);
            }
            None => {
                class_of[gi] = classes.len();
                classes.push(vec![gi]);
            }
        }
    }
    order.sort_by_key(|&g| class_of[g]);
    let pos_of: Vec<usize> = class_of.iter().map(|c| c + 1).collect();
    let mirror_of = |gi: usize, matcher: &mut congruent::Matcher| -> Option<usize> {
        let g = &groups[gi];
        if !g.mirror {
            // A left and a right the model builds apart: the later
            // position names the earlier.
            return (0..groups.len())
                .filter(|&i| pos_of[i] < pos_of[gi] && !groups[i].mirror)
                .filter(|&i| groups[i].material == g.material && groups[i].bought == g.bought)
                .find(|&i| matcher.mirrored(groups[i].solid, g.solid))
                .map(|i| pos_of[i]);
        }
        (0..groups.len())
            .find(|&i| {
                let o = &groups[i];
                !o.mirror
                    && (o.scale - g.scale).abs() < 1e-9
                    && matcher.fit(o.solid, g.solid).is_some()
            })
            .map(|i| pos_of[i])
    };

    // The rows of the lists, in position order, with what the lists say.
    let mut rows: Vec<lists::Row> = Vec::new();
    for &gi in &order {
        let g = &groups[gi];
        let mut row = lists::Row {
            pos: pos_of[gi],
            id: g.part_ids[0].clone(),
            name: g.name.clone(),
            group: g.assembly,
            part_ids: g.part_ids.clone(),
            material: g.material.clone(),
            thickness: g.thickness,
            blank: None,
            folded: None,
            section: None,
            weight: None,
            cut_length: None,
            area: None,
            holes: None,
            bends: Vec::new(),
            route: route_of(g),
            mirror_of: mirror_of(gi, &mut matcher),
            page: 0,
        };
        if let Some(b) = &g.blank {
            let f = features::features(b);
            row.blank = Some(b.max);
            row.folded = section::folded_extents(b, g.thickness);
            row.weight = flat::weight(b, &f, g.thickness, &g.material, meta);
            row.cut_length = Some(b.loops.iter().flatten().map(features::seg_len).sum::<f64>());
            row.area = Some(flat::net_area(&f));
            row.holes = Some(b.loops.len().saturating_sub(1));
            let solid = &view.solids[g.solid];
            if let (true, Some((n, t))) = (bar::solid_round(solid), bar::plate(solid)) {
                row.section = Some(bar::plate_label(solid, n, t, lang));
            }
            let plan = crate::bending::plan(b, g.thickness, &brake);
            row.bends = b
                .bends
                .iter()
                .enumerate()
                .map(|(i, x)| lists::BendRow {
                    nr: i + 1,
                    angle_deg: x.angle_deg,
                    direction: x.direction,
                    inside_radius: x.inside_radius,
                    allowance: x.allowance,
                    length: (x.b[0] - x.a[0]).hypot(x.b[1] - x.a[1]),
                    step: plan.as_ref().and_then(|p| p.step_of(&x.id)),
                })
                .collect();
        } else if g.bought {
            row.folded = Some(order_size(&view.solids[g.solid]));
        } else if let Some(ax) = bar::prism(&view.solids[g.solid]) {
            let solid = &view.solids[g.solid];
            row.weight = bar::volume(solid, ax)
                .zip(flat::density_of(&g.material, meta))
                .map(|(v, d)| v * 1e-9 * d);
            row.section = Some(match bar::plate(solid) {
                // Glass or wood cut to a strip is no steel section.
                _ if !flat::metal(&g.material) => {
                    let e = order_size(solid);
                    format!(
                        "{} × {} × {}",
                        text::mm(e[0]),
                        text::mm(e[1]),
                        text::mm(e[2])
                    )
                }
                Some((n, t)) => {
                    if row.thickness <= 0.0 {
                        row.thickness = t;
                    }
                    bar::plate_label(solid, n, t, lang)
                }
                None => bar::label(solid, ax, lang),
            });
        } else if let Some(ax) = bar::extrusion(&view.solids[g.solid]) {
            // A disc, nut or foot: no bar, but still weighed.
            row.weight = bar::volume(&view.solids[g.solid], ax)
                .zip(flat::density_of(&g.material, meta))
                .map(|(v, d)| v * 1e-9 * d);
        }
        if g.weight.is_some() {
            row.weight = g.weight;
        }
        rows.push(row);
    }
    // The class (position, sheet) of each row, and the lists' rows: one
    // per position, its parts from every group.
    let row_class: Vec<usize> = order.iter().map(|&g| class_of[g]).collect();
    let mut merged: Vec<lists::Row> = Vec::with_capacity(classes.len());
    for (k, r) in rows.iter().enumerate() {
        match merged.get_mut(row_class[k]) {
            Some(m) => m.part_ids.extend(r.part_ids.iter().cloned()),
            None => merged.push(r.clone()),
        }
    }
    let to_class =
        |owner: &[usize]| -> Vec<usize> { owner.iter().map(|&r| row_class[r]).collect() };

    // The assembly picture: every part placed as the view places it, a
    // sheet part folded from its blank, a part the view gives as made
    // (rolled, a bent tube) as that, anything else as its solid.
    let mut instances = Vec::new();
    for (k, &gi) in order.iter().enumerate() {
        let g = &groups[gi];
        for pl in &g.placed {
            let (m, p) = (pl.matrix, pl.position);
            let bent = g.blank.as_ref().is_some_and(|b| !b.bends.is_empty());
            let (shape, matrix, position) = match (&g.blank, pl.formed) {
                (Some(b), _) if bent => (
                    assembly::Shape::Blank {
                        blank: b,
                        thickness: g.thickness,
                    },
                    m,
                    p,
                ),
                (_, Some((fi, fm, fp))) => (
                    assembly::Shape::Solid(baked[fi].as_ref().unwrap_or(&view.solids[fi])),
                    fm,
                    fp,
                ),
                // A plate without bends is its solid, thickness and
                // holes included; placed by its neutral plane it needs
                // no skin offset.
                // A plate cut from a body (a cap, a disc) has no flat
                // outer skin to be placed by: the kernel gives it in place.
                (Some(_), None) if pl.neutral || !sheet_skin(&view.solids[g.solid]) => {
                    (assembly::Shape::Solid(&view.solids[g.solid]), m, p)
                }
                (Some(b), None) => (
                    assembly::Shape::Plate {
                        solid: &view.solids[g.solid],
                        blank: b,
                    },
                    m,
                    p,
                ),
                (None, None) => (
                    assembly::Shape::Solid(
                        baked[g.solid].as_ref().unwrap_or(&view.solids[g.solid]),
                    ),
                    m,
                    p,
                ),
            };
            instances.push(assembly::Instance {
                row: k,
                shape,
                matrix,
                position,
                tag: pl.tag,
                clear: flat::glass(&g.material),
            });
        }
    }
    let scene = assembly::scene(&instances);
    let meta = &{
        let mut m = meta.clone();
        let mut materials: Vec<&str> = Vec::new();
        for r in &merged {
            if r.route != lists::Route::Bought
                && !r.material.is_empty()
                && !materials.contains(&r.material.as_str())
            {
                materials.push(&r.material);
            }
        }
        let extents = scene.as_ref().map(|(sc, _, _)| sc.extents()).map(|e| {
            format!(
                "{} × {} × {}",
                text::mm(e[3] - e[0]),
                text::mm(e[4] - e[1]),
                text::mm(e[5] - e[2])
            )
        });
        m.summary = Summary {
            material: lists::materials_text(&materials, &merged, lang),
            weight: lists::total_kg(&merged, lang, true),
            extents: extents.unwrap_or_default(),
        };
        m
    };
    let iso = scene
        .as_ref()
        .and_then(|(sc, owner, _)| sc.render(iso::Dir::Iso).map(|iso| (iso, owner)));
    let iso_class: Option<Vec<usize>> = iso.as_ref().map(|(_, o)| to_class(o));
    let arrangement_plan =
        scene
            .as_ref()
            .filter(|_| iso.is_some())
            .and_then(|(sc, owner, tags)| {
                // One part still gets its three views on the approval drawing.
                let min_objects = if meta.is_approval() { 1 } else { 2 };
                arrangement::plan(sc, &to_class(owner), tags, &merged, min_objects)
            });
    let notes = arrangement_plan
        .as_ref()
        .map(|p| p.notes.clone())
        .unwrap_or_default();
    if meta.is_approval() {
        let exploded = iso
            .as_ref()
            .and_then(|_| {
                // Each kind of part (a row of the parts list) moves as one
                // piece: the top rail up, the base down, the balusters stay.
                // When all kinds share a centre, each part moves alone.
                let rows_of: Vec<usize> = instances.iter().map(|i| row_class[i.row]).collect();
                let alone: Vec<usize> = (0..instances.len()).collect();
                exploded::spread(&instances, &rows_of)
                    .or_else(|| exploded::spread(&instances, &alone))
            })
            .and_then(|moved| assembly::scene(&moved))
            .and_then(|(sc, owner, _)| sc.render(iso::Dir::Iso).map(|iso| (iso, to_class(&owner))));
        return approval::write(approval::Input {
            meta,
            lang,
            rows: &merged,
            iso: iso
                .as_ref()
                .zip(iso_class.as_ref())
                .map(|((i, _), o)| (i, o.as_slice())),
            exploded: exploded.as_ref().map(|(i, o)| (i, o.as_slice())),
            plan: arrangement_plan.as_ref(),
            notes,
            skipped,
        });
    }

    // Page plan: cover, assembly (+ parts list overflow), laser list,
    // bend list, then the sheets.
    let bom = lists::bom_table(&merged, lang);
    let laser = lists::laser_table(&merged, lang);
    let bend = lists::bend_table(&merged, lang);
    let laser_notes = [lang.t("laser_note")];
    let bend_notes = [lang.t("bend_list_note")];
    let bom_notes = [lang.t("balloon_note"), lang.t("order_note")];
    let a3_cap = {
        let area = lists::table_box(sheet::Paper::A3, &bom_notes);
        lists::Table::capacity(area[3] - area[1])
    };
    let a4_cap = {
        let area = lists::table_box(sheet::Paper::A4, &bom_notes);
        lists::Table::capacity(area[3] - area[1])
    };
    let has_cut = merged.iter().any(|r| r.blank.is_some());
    let has_bends = merged.iter().any(|r| !r.bends.is_empty());
    let laser_pages = if has_cut {
        lists::table_page_count(&laser, &laser_notes)
    } else {
        0
    };
    let bend_pages = if has_bends {
        lists::table_page_count(&bend, &bend_notes)
    } else {
        0
    };
    let cover_page = 0;
    let assembly_page = 1;
    // A complex assembly of several groups gets a sheet per group, each
    // with its part of the parts list (in A3 pieces when long); the
    // overview then names the groups instead of the positions.
    let visible_rows: Vec<usize> = match (&iso, &iso_class) {
        (Some((iso, _)), Some(owner_class)) => {
            let mut v: Vec<usize> = iso
                .owner
                .iter()
                .chain(iso.hidden.iter().map(|(o, _)| o))
                .filter_map(|&o| owner_class.get(o).copied())
                .collect();
            v.sort_unstable();
            v.dedup();
            v
        }
        _ => Vec::new(),
    };
    let split = assemblies.len() >= 2 && visible_rows.len() > MAX_BALLOONS;
    // (group, first row, end row) of each group sheet, rows in position
    // order within the group.
    let mut group_pages: Vec<(usize, Vec<usize>)> = Vec::new();
    if split {
        for g in 0..assemblies.len() {
            let members: Vec<usize> = (0..rows.len()).filter(|&k| rows[k].group == g).collect();
            if members.is_empty() {
                continue;
            }
            // The table has a total row: keep one place for it.
            let cap = a3_cap.saturating_sub(1).max(2);
            for chunk in members.chunks(cap) {
                group_pages.push((g, chunk.to_vec()));
            }
        }
    }
    // The parts list: on the assembly sheet with A4 overflow, or, when
    // the overview only names the groups, wholly on A4 behind it.
    let (overview_bom, bom_overflow) = if iso.is_none() || split {
        (None, bom.split(a4_cap, a4_cap))
    } else {
        let mut r = bom.split(a3_cap, a4_cap);
        let first = r.remove(0);
        (Some(first), r)
    };
    let group_page = if iso.is_some() {
        assembly_page + 1 + bom_overflow.len()
    } else {
        assembly_page + bom_overflow.len()
    };
    let arrangement_page = group_page + group_pages.len();
    let arrangement_pages = usize::from(arrangement_plan.is_some());
    let laser_page = arrangement_page + arrangement_pages;
    let bend_page = laser_page + laser_pages;
    let first_sheet = bend_page + bend_pages;
    // Bought parts come last and get no sheet.
    let drawn = classes.iter().filter(|c| !groups[c[0]].bought).count();
    let pages = first_sheet + drawn;
    for (k, row) in rows.iter_mut().enumerate() {
        row.page = first_sheet + row_class[k];
    }
    for (c, row) in merged.iter_mut().enumerate() {
        row.page = first_sheet + c;
    }

    let title = lists::dossier_title(meta, lang);
    let mut doc = Doc::new(DocInfo {
        title: title.clone(),
        author: meta.owner.clone(),
        creator: format!("kubuz-data-exchange {}", env!("CARGO_PKG_VERSION")),
        date: meta.date.clone(),
        lang: lang.code().into(),
    });
    for paper in sheet::Paper::ALL {
        let (w, h) = paper.size();
        let form = sheet::frame_form(paper, lang, meta.logo.as_ref(), &meta.owner, &meta.address)?;
        doc.add_form(paper.form_name(), w, h, form);
    }
    for _ in 0..first_sheet {
        doc.reserve_page();
    }

    // The key picture of every part sheet: the assembly once, in grey,
    // as a form; each sheet draws its own part over it.
    let key_scale = iso.as_ref().filter(|_| merged.len() >= 2).map(|(iso, _)| {
        let (bw, bh) = (iso.bbox[2] - iso.bbox[0], iso.bbox[3] - iso.bbox[1]);
        ((sheet::KEY_W - 4.0) / bw.max(1e-6)).min((sheet::KEY_H - 4.0) / bh.max(1e-6))
    });
    let mut keys: Vec<Option<sheet::Key>> = Vec::new();
    if let (Some(ks), Some((iso, _))) = (key_scale, iso.as_ref()) {
        let bb = iso.bbox;
        let (kw, kh) = ((bb[2] - bb[0]) * ks, (bb[3] - bb[1]) * ks);
        let local = |q: [f64; 2]| [(q[0] - bb[0]) * ks, (q[1] - bb[1]) * ks];
        let mut c = crate::pdf::Content::new();
        c.caps_butt_joins_round();
        c.width(0.1);
        c.stroke_gray(0.6);
        for pl in &iso.polylines {
            let pts = flat::thin(pl.iter().map(|q| local(*q)).collect());
            if pts.len() >= 2 {
                c.polyline(&pts, false);
            }
        }
        doc.add_form(sheet::KEY_FORM, kw, kh, c);
        for c in 0..classes.len() {
            let sub: Vec<assembly::Instance> = instances
                .iter()
                .filter(|i| row_class[i.row] == c)
                .map(|i| assembly::Instance { clear: false, ..*i })
                .collect();
            let part = assembly::scene(&sub)
                .and_then(|(sc, _, _)| sc.render(iso::Dir::Iso))
                .map(|one| {
                    let b = one.bbox;
                    let lines = one
                        .polylines
                        .iter()
                        .map(|pl| flat::thin(pl.iter().map(|q| local(*q)).collect()))
                        .collect::<Vec<_>>();
                    let mut at: Vec<[f64; 2]> = one
                        .boxes
                        .iter()
                        .filter(|q| q[2] >= q[0])
                        .map(|q| local([(q[0] + q[2]) / 2.0, (q[1] + q[3]) / 2.0]))
                        .collect();
                    if at.is_empty() {
                        at.push(local([(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]));
                    }
                    (lines, at)
                });
            keys.push(part.map(|(part, at)| sheet::Key {
                w: kw,
                h: kh,
                part,
                at,
            }));
        }
    }
    // The sheets first: they know their folded sizes.
    let mut sheets = Vec::with_capacity(classes.len());
    for (k, members) in classes.iter().enumerate() {
        let gi = members[0];
        let g = &groups[gi];
        if g.bought {
            continue;
        }
        let info = flat::SheetInfo {
            index: pos_of[gi],
            total: classes.len(),
            page: first_sheet + k,
            pages,
            title: &g.name,
            part_ids: &merged[k].part_ids,
            material: &g.material,
            thickness: g.thickness,
            weight: merged[k].weight,
            mirror_of: merged[k].mirror_of,
            bom_page: Some(assembly_page),
            key: keys.get(k).and_then(|x| x.as_ref()),
            brake: &brake,
        };
        let mut report = match &g.blank {
            Some(b) => flat::sheet(&mut doc, b, &info, meta, lang),
            None => folded::sheet(&mut doc, &view.solids[g.solid], &info, meta, lang),
        }
        .map_err(|e| format!("part {}: {e}", g.part_ids[0]))?;
        report.page = first_sheet + k;
        report.route = merged[k].route.name().into();
        report.mirror_of = merged[k].mirror_of;
        report.weight = merged[k].weight;
        report.cut_length = merged[k].cut_length;
        report.area = merged[k].area;
        report.holes = merged[k].holes;
        if merged[k].folded.is_none() {
            // A bar reads length, width, thickness: longest first.
            if let (Some(sz), Some(_)) = (report.size.as_mut(), bar::axis(&view.solids[g.solid])) {
                sz.sort_by(|a, b| b.total_cmp(a));
            }
            merged[k].folded = report.size;
            for (r, row) in rows.iter_mut().enumerate() {
                if row_class[r] == k {
                    row.folded = report.size;
                }
            }
        }
        sheets.push(report);
    }
    debug_assert_eq!(doc.page_count(), pages);

    // Front matter into the reserved pages.
    let bom = lists::bom_table(&merged, lang);
    let mut lists_report = Vec::new();
    lists_report.push(ListReport {
        kind: "cover".into(),
        title: lang.t("cover_title").into(),
        page: cover_page,
        pages: 1,
    });
    let mut assembly_report = None;
    let mut assembly_reports = Vec::new();
    let row_group: Vec<usize> = rows.iter().map(|r| r.group).collect();
    let class_group: Vec<usize> = merged.iter().map(|r| r.group).collect();
    let group_name = |g: usize| {
        let (key, name) = &assemblies[g];
        if name.is_empty() {
            key.clone()
        } else {
            name.clone()
        }
    };
    match &iso {
        Some((iso, owner_row)) => {
            let callouts: Vec<(usize, String, usize)> = if split {
                let mut v: Vec<(usize, String, usize)> = Vec::new();
                for (k, (g, _)) in group_pages.iter().enumerate() {
                    if v.iter().any(|(x, _, _)| x == g) {
                        continue;
                    }
                    let sheet_no = lang
                        .t("callout_sheet")
                        .replace("{}", &(group_page + k + 1).to_string());
                    v.push((
                        *g,
                        format!("{} · {}", group_name(*g), sheet_no),
                        group_page + k,
                    ));
                }
                v
            } else {
                Vec::new()
            };
            let overview = assembly::Page {
                caption: lang.t("assembly").into(),
                sub: if split {
                    lang.t("overview_note").into()
                } else {
                    String::new()
                },
                description: lang.t("assembly_title").into(),
                label: lang.t("assembly_title").into(),
                focus: None,
                marked: if split {
                    Vec::new()
                } else {
                    visible_rows.clone()
                },
                callouts,
                row_group: if split { &row_group } else { &class_group },
                group_key: None,
                approval: false,
                floor: scene
                    .as_ref()
                    .map(|(sc, _, _)| sc.extents())
                    .filter(|e| e[2] <= 0.5 && e[5] > 0.5)
                    .map(|e| [e[0], e[1], e[3], e[4]]),
            };
            // The overview balloons each position once; split, it names
            // the groups, which the groups' own rows know.
            let (overview_rows, overview_owner): (&[lists::Row], &[usize]) = if split {
                (&rows, owner_row)
            } else {
                (&merged, iso_class.as_deref().unwrap_or(&[]))
            };
            let r = assembly::sheet(
                &mut doc,
                assembly_page,
                pages,
                meta,
                lang,
                overview_rows,
                iso,
                overview_owner,
                overview_bom.clone().map(|r| (&bom, r)),
                &overview,
            );
            assembly_report = Some(r.clone());
            assembly_reports.push(r);
            // The group sheets.
            // A group sheet shows the cabinet as far as it is built when
            // that group goes on: the earlier groups as context, the
            // later ones left off, so the parts they would hide (back
            // walls, rails under the shelves) show and get their balloons.
            let built: Vec<Option<(iso::Iso, Vec<usize>)>> = (0..assemblies.len())
                .map(|g| {
                    let sub: Vec<assembly::Instance> = instances
                        .iter()
                        .copied()
                        .filter(|i| rows[i.row].group <= g)
                        .collect();
                    // The last group completes the assembly: its picture
                    // is the overview's, already drawn.
                    if sub.len() == instances.len() {
                        return None;
                    }
                    assembly::scene(&sub)
                        .and_then(|(sc, owner, _)| sc.render(iso::Dir::Iso).map(|iso| (iso, owner)))
                })
                .collect();
            // A group the rest hides wholly (spots under a roof) is seen
            // through the others: their edges drawn, hiding nothing.
            let through = |g: usize| {
                let sub: Vec<assembly::Instance> = instances
                    .iter()
                    .copied()
                    .filter(|i| rows[i.row].group <= g)
                    .map(|i| assembly::Instance {
                        clear: i.clear || rows[i.row].group != g,
                        ..i
                    })
                    .collect();
                assembly::scene(&sub)
                    .and_then(|(sc, owner, _)| sc.render(iso::Dir::Iso).map(|iso| (iso, owner)))
            };
            for (k, (g, members)) in group_pages.iter().enumerate() {
                let page = group_page + k;
                let (iso, owner_row) = match &built[*g] {
                    Some((i, o)) => (i, o.as_slice()),
                    None => (iso, owner_row.as_slice()),
                };
                // Mostly hidden counts too (wall rails under a roof): less
                // of its lines in sight than one and a half times the diagonal of its pictured box.
                let mine = |o: usize| owner_row.get(o).is_some_and(|&r| rows[r].group == *g);
                let in_sight: f64 = iso
                    .polylines
                    .iter()
                    .zip(&iso.owner)
                    .filter(|(_, &o)| mine(o))
                    .flat_map(|(pl, _)| pl.windows(2))
                    .map(|w| ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt())
                    .sum();
                let reach: f64 = iso
                    .boxes
                    .iter()
                    .enumerate()
                    .filter(|(o, q)| mine(*o) && q[2] > q[0])
                    .map(|(_, q)| ((q[2] - q[0]).powi(2) + (q[3] - q[1]).powi(2)).sqrt())
                    .sum();
                let shown = in_sight > 0.0 && in_sight >= 1.5 * reach;
                let seen_through = (!shown).then(|| through(*g)).flatten();
                let (iso, owner_row) = match &seen_through {
                    Some((i, o)) => (i, o.as_slice()),
                    None => (iso, owner_row),
                };
                let seen: Vec<usize> = iso
                    .owner
                    .iter()
                    .chain(iso.hidden.iter().map(|(o, _)| o))
                    .filter_map(|&o| owner_row.get(o).copied())
                    .collect();
                let sub_rows: Vec<lists::Row> = members.iter().map(|&i| rows[i].clone()).collect();
                let table = lists::bom_table(&sub_rows, lang);
                let chunks = group_pages.iter().filter(|(x, _)| x == g).count();
                let nth = group_pages[..=k].iter().filter(|(x, _)| x == g).count();
                let mut sub = group_name(*g);
                if chunks > 1 {
                    sub.push_str(&format!(" ({nth}/{chunks})"));
                }
                let pg = assembly::Page {
                    caption: lang.t("sub_assembly").into(),
                    sub: sub.clone(),
                    description: format!("{} · {}", lang.t("sub_assembly_title"), sub),
                    label: format!("{} · {}", lang.t("sub_assembly_title"), sub),
                    focus: Some(*g),
                    marked: members
                        .iter()
                        .copied()
                        .filter(|m| seen.contains(m))
                        .collect(),
                    callouts: Vec::new(),
                    row_group: &row_group,
                    group_key: Some(assemblies[*g].0.clone()),
                    approval: false,
                    floor: None,
                };
                // The title block speaks of this sub-assembly: its own
                // materials, weight and size.
                let in_group: Vec<usize> = group_pages
                    .iter()
                    .filter(|(x, _)| x == g)
                    .flat_map(|(_, m)| m.iter().copied())
                    .collect();
                let group_rows: Vec<lists::Row> =
                    in_group.iter().map(|&i| rows[i].clone()).collect();
                let group_meta = {
                    let mut m = meta.clone();
                    let mut materials: Vec<&str> = Vec::new();
                    for r in &group_rows {
                        if r.route != lists::Route::Bought
                            && !r.material.is_empty()
                            && !materials.contains(&r.material.as_str())
                        {
                            materials.push(&r.material);
                        }
                    }
                    let parts: Vec<assembly::Instance> = instances
                        .iter()
                        .copied()
                        .filter(|i| in_group.contains(&i.row))
                        .collect();
                    let extents = assembly::scene(&parts).map(|(sc, _, _)| {
                        let e = sc.extents();
                        format!(
                            "{} × {} × {}",
                            text::mm(e[3] - e[0]),
                            text::mm(e[4] - e[1]),
                            text::mm(e[5] - e[2])
                        )
                    });
                    m.summary = Summary {
                        material: lists::materials_text(&materials, &group_rows, lang),
                        weight: lists::total_kg(&group_rows, lang, true),
                        extents: extents.unwrap_or_default(),
                    };
                    m
                };
                let n = table.rows.len();
                let r = assembly::sheet(
                    &mut doc,
                    page,
                    pages,
                    &group_meta,
                    lang,
                    &rows,
                    iso,
                    owner_row,
                    Some((&table, 0..n)),
                    &pg,
                );
                assembly_reports.push(r);
                lists_report.push(ListReport {
                    kind: "subassembly".into(),
                    title: pg.label.clone(),
                    page,
                    pages: 1,
                });
            }
            lists_report.push(ListReport {
                kind: "assembly".into(),
                title: lang.t("assembly_title").into(),
                page: assembly_page,
                pages: 1,
            });
            // Overflow of the parts list on A4.
            for (k, r) in bom_overflow.iter().enumerate() {
                let page = assembly_page + 1 + k;
                let (mut c, _) = lists::begin(sheet::Paper::A4, lang, &bom_notes);
                let area = lists::table_box(sheet::Paper::A4, &bom_notes);
                bom.draw_across(&mut c, &mut doc, page, area, r.clone());
                lists::finish(
                    &mut doc,
                    page,
                    sheet::Paper::A4,
                    lang,
                    meta,
                    c,
                    lang.t("bom_title"),
                    "-",
                    pages,
                    &format!("{} {}", lang.t("bom_title"), k + 1),
                );
            }
            if !bom_overflow.is_empty() {
                lists_report.push(ListReport {
                    kind: "bom".into(),
                    title: lang.t("bom_title").into(),
                    page: assembly_page + 1,
                    pages: bom_overflow.len(),
                });
            }
        }
        None => {
            let n = assembly::bom_only(&mut doc, assembly_page, pages, meta, lang, &bom);
            debug_assert_eq!(n, bom_overflow.len());
            lists_report.push(ListReport {
                kind: "bom".into(),
                title: lang.t("bom_title").into(),
                page: assembly_page,
                pages: n,
            });
        }
    }
    let arrangement_report = arrangement_plan.as_ref().map(|plan| {
        let r = arrangement::sheet(&mut doc, arrangement_page, pages, meta, lang, plan);
        lists_report.push(ListReport {
            kind: "arrangement".into(),
            title: lang.t("arrangement_title").into(),
            page: arrangement_page,
            pages: 1,
        });
        r
    });
    if has_cut {
        lists::table_pages(
            &mut doc,
            laser_page,
            pages,
            meta,
            lang,
            &laser,
            lang.t("laser_title"),
            &laser_notes,
        );
        lists_report.push(ListReport {
            kind: "laser".into(),
            title: lang.t("laser_title").into(),
            page: laser_page,
            pages: laser_pages,
        });
    }
    if has_bends {
        lists::table_pages(
            &mut doc,
            bend_page,
            pages,
            meta,
            lang,
            &bend,
            lang.t("bend_title"),
            &bend_notes,
        );
        lists_report.push(ListReport {
            kind: "bend".into(),
            title: lang.t("bend_title").into(),
            page: bend_page,
            pages: bend_pages,
        });
    }
    lists_report.sort_by_key(|l| l.page);
    let mut sections: Vec<(String, usize, usize)> = lists_report
        .iter()
        .filter(|l| l.kind != "cover")
        .map(|l| (l.title.clone(), l.page, l.page + l.pages - 1))
        .collect();
    sections.push((lang.t("details").into(), first_sheet, pages - 1));
    lists::cover(
        &mut doc,
        cover_page,
        pages,
        meta,
        lang,
        &lists::CoverInfo {
            rows: &merged,
            sections,
        },
    );

    // Bookmarks: the front matter, then every sheet under "details".
    for l in &lists_report {
        doc.add_outline(&[], &l.title, l.page);
    }
    for (k, s) in sheets.iter().enumerate() {
        let r = &merged[k];
        let name = if r.part_ids.len() > 1 {
            format!("{} · {} ({}×)", s.label, r.name, r.part_ids.len())
        } else {
            format!("{} · {}", s.label, r.name)
        };
        doc.add_outline(&[lang.t("details")], &name, s.page);
    }
    Ok(DrawingsExport {
        pdf: doc.finish(),
        sheets,
        skipped,
        lists: lists_report,
        assembly: assembly_report,
        assemblies: assembly_reports,
        arrangement: arrangement_report,
        notes,
    })
}

/// [`write_drawings`] from the view's JSON text and the meta's (`{}` for
/// the defaults).
pub fn write_drawings_json(view_json: &str, meta_json: &str) -> Result<DrawingsExport, String> {
    let view: View = serde_json::from_str(view_json).map_err(|e| format!("view: {e}"))?;
    let meta_json = if meta_json.trim().is_empty() {
        "{}"
    } else {
        meta_json
    };
    let meta: Meta = serde_json::from_str(meta_json).map_err(|e| format!("meta: {e}"))?;
    write_drawings(&view, &meta)
}

/// Standard base64 with padding.
pub fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        s.push(T[(n >> 18) as usize & 63] as char);
        s.push(T[(n >> 12) as usize & 63] as char);
        s.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        s.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    s
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_approval;
#[cfg(test)]
mod tests_bays;
#[cfg(test)]
mod tests_congruent;
#[cfg(test)]
mod tests_exploded;
#[cfg(test)]
mod tests_revolved;
#[cfg(test)]
mod tests_stair;

/// Whether the solid's outer skin is one plane, as a sheet's is.
fn sheet_skin(solid: &crate::view::Solid) -> bool {
    let mut normal: Option<[f64; 3]> = None;
    for f in solid.faces.iter().filter(|f| f.role == "outerSkin") {
        let Some(crate::view::Surface::Plane { normal: n, .. }) = solid.surfaces.get(f.surface)
        else {
            return false;
        };
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        let n = [n[0] / l, n[1] / l, n[2] / l];
        match normal {
            None => normal = Some(n),
            Some(m) if m[0] * n[0] + m[1] * n[1] + m[2] * n[2] < 0.9999 => return false,
            _ => {}
        }
    }
    normal.is_some()
}

/// A bought part's size as it is ordered: its box in its own frame,
/// longest side first.
pub(super) fn order_size(solid: &crate::view::Solid) -> [f64; 3] {
    let mut e = [0, 1, 2].map(|i| {
        let (lo, hi) = solid
            .vertices
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p[i]), hi.max(p[i]))
            });
        if hi >= lo {
            hi - lo
        } else {
            0.0
        }
    });
    e.sort_by(|a, b| b.total_cmp(a));
    e
}
