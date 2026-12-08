//! The exact-geometry view, as the Kubuz kernel writes it. This crate has no
//! sheet-metal knowledge: it only reads this document.
//!
//! Rules the kernel keeps and the writer relies on:
//!
//! - every edge is used exactly twice across a solid's faces, once each way;
//! - vertices are shared by index, never welded by tolerance;
//! - an edge runs along its curve's own direction from `start` to `end`
//!   (a circle turns counter-clockwise about its axis, a spline goes from
//!   its first control point to its last);
//! - a face's first loop is its outer bound, the rest are holes;
//! - identical parts share one solid.

use serde::Deserialize;

pub type P3 = [f64; 3];

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    #[serde(default = "mm")]
    pub units: String,
    pub solids: Vec<Solid>,
    #[serde(default)]
    pub parts: Vec<Part>,
    /// Tiling texture sets a part can name with `texture` (GLB and USDZ).
    #[serde(default)]
    pub textures: Vec<Texture>,
    /// The shop's press brake, for the proposed bend sequence of each
    /// DXF blank; a generic set when absent.
    #[serde(default)]
    pub press_brake: Option<crate::bending::PressBrake>,
}

/// One tiling texture set, laid on box-projected UVs in the solid's own
/// frame where 1 UV unit is 1 metre (as the app's viewer lays it).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Texture {
    pub id: String,
    /// Colour map, multiplied with the part's colour.
    #[serde(default)]
    pub base_color: Option<Image>,
    /// Tangent-space normal map, OpenGL convention (green up).
    #[serde(default)]
    pub normal: Option<Image>,
    /// Roughness in the green channel, multiplied with the part's roughness;
    /// red and blue should be white (glTF reads metalness from blue).
    #[serde(default)]
    pub roughness: Option<Image>,
    /// Tiles per metre.
    #[serde(default = "one")]
    pub repeat: f64,
    /// Turn of the texture on the surface, degrees.
    #[serde(default)]
    pub rotation_deg: f64,
    #[serde(default = "one")]
    pub normal_scale: f64,
    /// `uv`: the images are laid on each solid's own `mesh.uvs` (0..1, `v`
    /// down as glTF), once, as a product photo or a prop's own texture;
    /// `repeat` and `rotationDeg` are left off. A part whose solid has no uv
    /// per vertex gets the plain look. Default `box`, the tiling above.
    #[serde(default)]
    pub mapping: TextureMapping,
    /// Cut out where the colour map's alpha is under this (leaves, lace): GLB
    /// `alphaMode: MASK`, USDZ an opacity threshold. Needs a PNG colour map.
    #[serde(default)]
    pub alpha_cutoff: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TextureMapping {
    #[default]
    Box,
    Uv,
}

/// A PNG or JPEG image, base64.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Image {
    pub mime: String,
    pub data: String,
}

fn one() -> f64 {
    1.0
}

fn mm() -> String {
    "mm".into()
}

/// A solid is either the kernel's B-rep (vertices, curves, edges, surfaces,
/// faces) or, for geometry that was only ever a mesh, a closed triangle
/// `mesh`. The writer turns a mesh into planar faces first
/// ([`crate::mesh::mesh_to_brep`]).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Solid {
    pub id: String,
    #[serde(default)]
    pub vertices: Vec<P3>,
    #[serde(default)]
    pub curves: Vec<Curve>,
    #[serde(default)]
    pub edges: Vec<Edge>,
    #[serde(default)]
    pub surfaces: Vec<Surface>,
    #[serde(default)]
    pub faces: Vec<Face>,
    #[serde(default)]
    pub mesh: Option<Mesh>,
    /// Holes drawn by texture rather than triangles (GLB and USDZ only).
    #[serde(default)]
    pub cutout: Option<Cutout>,
    /// Ambient occlusion baked for this solid where it stands (GLB and USDZ
    /// only): a grey PNG or JPEG, white where the surface is open, laid on
    /// the mesh's `uvs1`. Multiplies the light the surface gets.
    #[serde(default)]
    pub occlusion: Option<Image>,
    /// The brake bends of a flat blank (the kernel writes them only when
    /// the view is flat). The DXF writer draws them on the BEND layer.
    #[serde(default)]
    pub bends: Vec<Bend>,
    /// The milled pockets, blind holes and countersinks of a sheet. The
    /// DXF writer draws their openings on the MILL layers, not as cuts.
    #[serde(default)]
    pub mills: Vec<Mill>,
}

/// One milled pocket, blind hole or countersunk hole of a sheet: which
/// skin loop is its opening and, for a through mill, which loop on the
/// other skin the laser cuts.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mill {
    #[serde(default)]
    pub id: String,
    /// `outer` or `inner`: the skin the tool enters.
    pub entry: String,
    #[serde(default)]
    pub through: bool,
    #[serde(default)]
    pub depth: f64,
    #[serde(default)]
    pub countersink: Option<MillCountersink>,
    /// `[face, loop]`: the opening in the entry skin.
    pub opening: [usize; 2],
    /// `[face, loop]`: where a through mill leaves the other skin.
    #[serde(default)]
    pub exit: Option<[usize; 2]>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MillCountersink {
    pub angle_deg: f64,
    pub diameter: f64,
}

/// One brake bend on a flat blank: the centre line of its bend zone on the
/// sheet's zero (w = 0), the unsigned fold angle, which way the flange
/// folds seen from the outer skin, the inside radius and the allowance.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bend {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub zone_id: String,
    pub angle_deg: f64,
    pub direction: BendDirection,
    #[serde(default)]
    pub inside_radius: f64,
    #[serde(default)]
    pub allowance: f64,
    pub line: [P3; 2],
}

/// `down` folds the flange away from the outer skin's normal; `up` folds
/// it toward whoever looks at the outer skin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BendDirection {
    Up,
    Down,
}

impl BendDirection {
    pub fn label(self) -> &'static str {
        match self {
            BendDirection::Up => "UP",
            BendDirection::Down => "DOWN",
        }
    }
}

/// A closed triangle mesh in millimetres: `triangles` index `vertices`,
/// counter-clockwise seen from outside. Vertices may be duplicated; the
/// writer welds them.
#[derive(Clone, Debug, Deserialize)]
pub struct Mesh {
    pub vertices: Vec<P3>,
    pub triangles: Vec<[usize; 3]>,
    /// One unit normal per vertex, for the mesh file writers (GLB, OBJ):
    /// a cylinder then shades smooth. The STEP writer ignores it.
    #[serde(default)]
    pub normals: Vec<P3>,
    /// One texture coordinate per vertex, 0..1 over the solid's
    /// [`Cutout`] mask (GLB and USDZ only; ignored without a cutout).
    #[serde(default)]
    pub uvs: Vec<[f64; 2]>,
    /// A second coordinate per vertex, 0..1 over the solid's occlusion map,
    /// v down from the top like `uvs` (GLB and USDZ only; ignored without one).
    #[serde(default)]
    pub uvs1: Vec<[f64; 2]>,
}

/// A see-through pattern punched out of a solid's surface (a perforated
/// sheet the app draws solid): one byte per pixel, rows from v = 0, 0 is a
/// hole and anything else is sheet. Laid on the mesh's `uvs`; GLB writes it
/// as `alphaMode: MASK`, USDZ as an opacity threshold.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cutout {
    pub width: u32,
    pub height: u32,
    /// `width × height` bytes, base64.
    pub mask: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Curve {
    Line,
    Circle {
        center: P3,
        axis: P3,
        radius: f64,
    },
    #[serde(rename_all = "camelCase")]
    Bspline {
        degree: usize,
        control_points: Vec<P3>,
        knots: Vec<f64>,
        multiplicities: Vec<usize>,
    },
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Edge {
    pub start: usize,
    pub end: usize,
    pub curve: usize,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Surface {
    Plane {
        origin: P3,
        normal: P3,
    },
    Cylinder {
        origin: P3,
        axis: P3,
        radius: f64,
    },
    /// A right circular cone: `radius` at `origin`, growing by
    /// tan(`semiAngleDeg`) per millimetre along `axis` (shrinking when the
    /// angle is negative). The normal points away from the axis.
    #[serde(rename_all = "camelCase")]
    Cone {
        origin: P3,
        axis: P3,
        radius: f64,
        semi_angle_deg: f64,
    },
    /// A torus about `axis` through `center`: the tube's centre circle has
    /// `majorRadius`, the tube `minorRadius`. The normal points away from
    /// the tube's centre circle.
    #[serde(rename_all = "camelCase")]
    Torus {
        center: P3,
        axis: P3,
        major_radius: f64,
        minor_radius: f64,
    },
    /// Degree 1 between two B-spline curves (indices into `curves`) with the
    /// same degree and knots. u follows the curves, v runs from `top` to
    /// `bottom`; the normal is du × dv.
    RuledBspline {
        top: usize,
        bottom: usize,
    },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Face {
    pub surface: usize,
    pub same_sense: bool,
    pub loops: Vec<Vec<LoopEdge>>,
    #[serde(default)]
    pub feature_id: String,
    #[serde(default)]
    pub zone_id: String,
    #[serde(default)]
    pub role: String,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct LoopEdge {
    pub edge: usize,
    pub forward: bool,
}

/// One placed part. World point = `matrix` · local point + `position`.
///
/// `matrix` is normally a rotation. It may also be a reflection or carry a
/// uniform scale: such a part gets its own baked solid in the file instead of
/// a placement ([`crate::step::bake`]).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub id: String,
    pub solid: String,
    #[serde(default)]
    pub material: String,
    #[serde(default)]
    pub thickness: f64,
    /// Display colour as `#rrggbb` (the kernel never writes one; an app
    /// adds it from its material library). Written as a STYLED_ITEM.
    #[serde(default)]
    pub color: Option<String>,
    /// A short marking for the laser (the part's position, `02.1`): the DXF
    /// flat pattern writes it in single strokes on its ENGRAVE layer. Only
    /// the DXF writer reads it; the first part of a blank decides.
    #[serde(default)]
    pub engrave: Option<String>,
    /// PBR metalness in 0..1 from the app's material library. Only the
    /// GLB and OBJ writers read it.
    #[serde(default)]
    pub metalness: Option<f64>,
    /// PBR roughness in 0..1, as `metalness`.
    #[serde(default)]
    pub roughness: Option<f64>,
    /// How much of the part is seen, 0..1: glass is about 0.3. Missing is
    /// 1, opaque. Only the GLB, OBJ and USDZ writers read it.
    #[serde(default)]
    pub opacity: Option<f64>,
    #[serde(default)]
    pub position: P3,
    /// Degrees, R = Rx · Ry · Rz. Used only when `matrix` is missing.
    #[serde(default)]
    pub rotation: P3,
    /// R row by row.
    #[serde(default)]
    pub matrix: Option<[P3; 3]>,
    /// The part's name per language (`nl`, `en`, `fr`), for the parts list
    /// and the sheet titles. The id is used when it is missing.
    #[serde(default)]
    pub name: Option<std::collections::HashMap<String, String>>,
    /// The group (sub-assembly) the part belongs to: a complex assembly
    /// gets a sheet per group.
    #[serde(default)]
    pub group: Option<String>,
    /// The group's name per language.
    #[serde(default)]
    pub group_name: Option<std::collections::HashMap<String, String>>,
    /// What the part is in a cabinet's or a rack's layout, from the
    /// template: an `upright` divides the front into bays, a `level` is a
    /// shelf, a shelf frame or a rail inside a bay. The general
    /// arrangement sheet chains the bays and levels from these. When no
    /// part carries one, the bays are guessed from the parts' proportions
    /// and the export says so ([`crate::drawing::Note`]).
    #[serde(default)]
    pub arrangement: Option<Arrangement>,
    /// The id of a texture set in the view's `textures` (GLB and USDZ only).
    #[serde(default)]
    pub texture: Option<String>,
    /// The part as made, for a part whose `solid` is a flat blank the
    /// drawings cannot form themselves: a rolled shell, a bent tube. Only
    /// the pictures of the drawings read it; the parts list, the weights
    /// and the flat patterns keep reading `solid` (0.17.1).
    #[serde(default)]
    pub formed: Option<Formed>,
    /// The pose places the flat solid's neutral plane, not its outer
    /// skin: a flat part the app shows flat, as its own viewer draws it.
    /// The drawings then place a flat plate as it is, without the skin
    /// offset a folded pose needs (0.17.1).
    #[serde(default)]
    pub neutral: bool,
    /// A bought part (a grating, a stock article): the drawings list it
    /// with its name and order size, draw no sheet for it and leave it out
    /// of the laser list and the DXF (0.23.0).
    #[serde(default)]
    pub bought: bool,
    /// Its weight per piece in kg, when the app knows it (a bought part's
    /// catalogue weight); else the drawings weigh it from its shape.
    #[serde(default)]
    pub weight: Option<f64>,
    /// The body's stock density in kg/m³ from the model; the drawings weigh
    /// the part with it unless the shop sets one for its material.
    #[serde(default)]
    pub density: Option<f64>,
}

/// A part as made: a solid of the view and its own pose, as [`Part`]
/// places its solid (`matrix` row by row, then `position`).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Formed {
    pub solid: String,
    #[serde(default)]
    pub position: P3,
    pub matrix: [P3; 3],
}

/// A part's place in a cabinet's layout:
/// `{ "role": "upright" }` or `{ "role": "level", "bay": 1 }`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Arrangement {
    pub role: ArrangementRole,
    /// For a level: the bay it belongs to, 0-based from the left (the
    /// lowest x) between the uprights' centres. Without it a level
    /// belongs to every bay it spans at least half of.
    #[serde(default)]
    pub bay: Option<usize>,
}

/// `upright`, `level`, or anything else (`other`, a role this version
/// does not know): neither, the part is left out of the bays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ArrangementRole {
    Upright,
    Level,
    #[serde(other)]
    Other,
}

/// The text for `lang` of a name per language: that language, else
/// English, else any.
pub fn name_in(
    name: &Option<std::collections::HashMap<String, String>>,
    lang: &str,
) -> Option<String> {
    let m = name.as_ref()?;
    let pick = |k: &str| m.get(k).map(|s| s.trim()).filter(|s| !s.is_empty());
    pick(lang)
        .or_else(|| pick("en"))
        .or_else(|| {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            keys.into_iter().find_map(|k| pick(k))
        })
        .map(str::to_string)
}

/// What a part's matrix is, once the rotation part is taken out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pose {
    /// A proper rotation: the part is placed, not copied.
    Rotation,
    /// `scale` × an orthogonal matrix with determinant `det` (±1).
    Similar { scale: f64, det: f64 },
    /// Shear or non-uniform scale: not something a solid survives.
    Other,
}

impl Part {
    /// The colour as red, green and blue in 0..1, or `None` when there is
    /// none. A string that is not `#rrggbb` is an error, not a wrong colour.
    pub fn rgb(&self) -> Result<Option<[f64; 3]>, String> {
        let Some(c) = &self.color else {
            return Ok(None);
        };
        let hex = c.trim().trim_start_matches('#');
        let bad = || format!("part {}: colour {c:?} is not #rrggbb", self.id);
        if hex.len() != 6 || !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
            return Err(bad());
        }
        let ch = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| bad());
        Ok(Some([
            f64::from(ch(0)?) / 255.0,
            f64::from(ch(2)?) / 255.0,
            f64::from(ch(4)?) / 255.0,
        ]))
    }

    /// Classify [`Part::rows`].
    pub fn pose(&self) -> Pose {
        let m = self.rows();
        let col = |j: usize| [m[0][j], m[1][j], m[2][j]];
        let dot = |a: P3, b: P3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let lens = [0, 1, 2].map(|j| dot(col(j), col(j)).sqrt());
        let scale = lens[0];
        if scale < 1e-12 {
            return Pose::Other;
        }
        let tol = 1e-9 * scale;
        if (lens[1] - scale).abs() > tol || (lens[2] - scale).abs() > tol {
            return Pose::Other;
        }
        for (i, j) in [(0, 1), (1, 2), (0, 2)] {
            if dot(col(i), col(j)).abs() > tol * scale {
                return Pose::Other;
            }
        }
        let det = det3(m) / (scale * scale * scale);
        if (scale - 1.0).abs() <= 1e-9 && det > 0.0 {
            Pose::Rotation
        } else {
            Pose::Similar {
                scale,
                det: det.signum(),
            }
        }
    }
}

pub fn det3(m: [P3; 3]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

impl Part {
    /// The rotation as rows of a 3 × 3 matrix.
    pub fn rows(&self) -> [P3; 3] {
        if let Some(m) = self.matrix {
            return m;
        }
        let [x, y, z] = self.rotation.map(f64::to_radians);
        let rx = [
            [1.0, 0.0, 0.0],
            [0.0, x.cos(), -x.sin()],
            [0.0, x.sin(), x.cos()],
        ];
        let ry = [
            [y.cos(), 0.0, y.sin()],
            [0.0, 1.0, 0.0],
            [-y.sin(), 0.0, y.cos()],
        ];
        let rz = [
            [z.cos(), -z.sin(), 0.0],
            [z.sin(), z.cos(), 0.0],
            [0.0, 0.0, 1.0],
        ];
        mul(mul(rx, ry), rz)
    }
}

fn mul(a: [P3; 3], b: [P3; 3]) -> [P3; 3] {
    let mut m = [[0.0; 3]; 3];
    for (i, row) in m.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    m
}
