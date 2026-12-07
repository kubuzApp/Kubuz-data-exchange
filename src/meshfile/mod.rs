//! Mesh files from a view whose solids are triangle meshes: **GLB**
//! (glTF 2.0, binary), **STL** (binary), **OBJ** with its MTL and **USDZ**
//! (for AR on Apple devices).
//!
//! These are for looking at, rendering and printing a product, not for
//! making it: a cylinder is facets, so nothing here unfolds or cuts. STEP
//! and DXF stay the production files.
//!
//! Units and axes, per format's own habit:
//!
//! - GLB: metres, Y up. The meshes stay in millimetres, Z up; the root node
//!   scales by 0.001 and turns Z up into Y up.
//! - STL: millimetres, Z up, every part placed and merged.
//! - OBJ: millimetres, Y up, one object per part.
//! - USDZ: metres, Y up, the same root transform and tree as GLB.
//!
//! A solid without a `mesh` (an exact B-rep) is skipped with a reason, and
//! so are the parts that use it: the app sends the kernel's triangles.

mod cutout;
pub mod glb;
pub mod obj;
pub mod stl;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_cutout;
#[cfg(test)]
mod tests_occlusion;
#[cfg(test)]
mod tests_textures;
#[cfg(test)]
mod tests_uv_textures;
pub mod usdz;

use std::collections::HashMap;

use serde::Deserialize;

use crate::view::{self, name_in, Part, Pose, View, P3};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    Glb,
    Stl,
    Obj,
    Usdz,
}

/// `{ "format": "glb" | "stl" | "obj" | "usdz", "name": "…", "lang": "nl",
/// "anchoring": "floor" | "wall", "share": true }`.
#[derive(Clone, Debug, Deserialize)]
pub struct Options {
    pub format: Format,
    /// The file name without extension, and the GLB root node's name.
    #[serde(default = "default_name")]
    pub name: String,
    /// The language of the part and group names (`nl`, `en`, `fr`).
    #[serde(default = "default_lang")]
    pub lang: String,
    /// USDZ only: where AR puts the product, on the floor or against a
    /// wall. Missing leaves the file without an anchor.
    #[serde(default)]
    pub anchoring: Option<Anchoring>,
    /// GLB and USDZ: equal parts share one mesh (same solid, same look,
    /// turned or moved only) instead of each carrying its own copy. For AR,
    /// where the file has to be small; an export to edit keeps them apart.
    #[serde(default)]
    pub share: bool,
    /// GLB only: positions as 16-bit integers and normals as 8-bit
    /// (`KHR_mesh_quantization`, required), about half the geometry. For a
    /// viewer that reads the extension, such as three.js; Scene Viewer does
    /// not.
    #[serde(default)]
    pub quantize: bool,
}

/// The real surface an AR viewer looks for before it shows the product.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Anchoring {
    Floor,
    Wall,
}

fn default_name() -> String {
    "model".into()
}

fn default_lang() -> String {
    "nl".into()
}

/// One written file.
#[derive(Clone, Debug)]
pub struct MeshFile {
    pub name: String,
    pub mime: &'static str,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct MeshOut {
    pub files: Vec<MeshFile>,
    /// `(id, message)` of every solid and part left out.
    pub skipped: Vec<(String, String)>,
}

impl MeshOut {
    /// `{ ok, files: [{ name, mime, data (base64) }], skipped: [{ id, message }] }`.
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "ok": true,
            "files": self.files.iter().map(|f| serde_json::json!({
                "name": f.name,
                "mime": f.mime,
                "data": crate::drawing::base64(&f.data),
            })).collect::<Vec<_>>(),
            "skipped": self.skipped.iter().map(|(id, message)| serde_json::json!({
                "id": id,
                "message": message,
            })).collect::<Vec<_>>(),
        })
    }
}

/// A solid's triangles in its own frame (millimetres).
#[derive(Clone, Debug)]
pub struct SceneMesh {
    pub positions: Vec<P3>,
    /// Unit normals per vertex, or empty.
    pub normals: Vec<P3>,
    pub triangles: Vec<[u32; 3]>,
    /// One coordinate per vertex on the solid's cutout mask, or empty.
    pub uvs: Vec<[f64; 2]>,
    /// Index in [`Scene::cutouts`]: the holes drawn by texture.
    pub cutout: Option<usize>,
    /// One coordinate per vertex on the solid's occlusion map, or empty.
    pub uvs1: Vec<[f64; 2]>,
    /// Index in [`Scene::occlusions`]: the baked ambient occlusion.
    pub occlusion: Option<usize>,
}

/// A look: colour, metalness and roughness.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneMaterial {
    /// The material's name in the app (`RVS 304`), may be empty.
    pub name: String,
    pub rgb: [f64; 3],
    pub metalness: f64,
    pub roughness: f64,
    /// 1 is opaque, lower is seen through (glass).
    pub opacity: f64,
    /// Index in [`Scene::textures`].
    pub texture: Option<usize>,
    /// Index in [`Scene::cutouts`]: a mask that punches holes, laid on the
    /// mesh's own `uvs` (the tiling texture is then left off).
    pub cutout: Option<usize>,
    /// Index in [`Scene::occlusions`]: baked ambient occlusion on the mesh's `uvs1`.
    pub occlusion: Option<usize>,
}

/// An image ready to embed.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneImage {
    pub mime: &'static str,
    pub data: Vec<u8>,
}

impl SceneImage {
    pub fn extension(&self) -> &'static str {
        if self.mime == "image/png" {
            "png"
        } else {
            "jpg"
        }
    }
}

/// A texture set ready to write: images decoded, the tiling in UV units.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneTexture {
    pub id: String,
    pub base_color: Option<SceneImage>,
    pub normal: Option<SceneImage>,
    pub roughness: Option<SceneImage>,
    /// Tiles per metre: the UVs are metres.
    pub repeat: f64,
    pub rotation_deg: f64,
    pub normal_scale: f64,
    /// Laid on the mesh's own `uvs` (glTF `v` down), not box-projected.
    pub uv_mapped: bool,
    /// Alpha below this is cut away; only with a colour map.
    pub alpha_cutoff: Option<f64>,
}

/// A part ready to write: which mesh, which look, where.
#[derive(Clone, Debug)]
pub struct ScenePart {
    pub id: String,
    pub name: String,
    /// Group id and its name, when the part has one.
    pub group: Option<(String, String)>,
    pub mesh: usize,
    pub material: usize,
    /// Linear part of the pose: a rotation, or a mirror image or uniform
    /// scale of one.
    pub matrix: [P3; 3],
    pub position: P3,
    pub material_name: String,
    pub thickness: f64,
}

impl ScenePart {
    pub fn mirrored(&self) -> bool {
        view::det3(self.matrix) < 0.0
    }

    pub fn is_rotation(&self) -> bool {
        let p = Part {
            id: String::new(),
            solid: String::new(),
            material: String::new(),
            thickness: 0.0,
            color: None,
            engrave: None,
            metalness: None,
            roughness: None,
            opacity: None,
            position: [0.0; 3],
            rotation: [0.0; 3],
            matrix: Some(self.matrix),
            name: None,
            group: None,
            group_name: None,
            arrangement: None,
            texture: None,
            formed: None,
            neutral: false,
            bought: false,
            weight: None,
            density: None,
        };
        p.pose() == Pose::Rotation
    }

    /// Whether the writers place the part's own mesh with its matrix rather
    /// than bake it: a rotation, and with `share` also a rotation times a
    /// uniform scale (a maquette), which every viewer draws right. A mirror
    /// image is always baked: not every viewer turns its faces round.
    pub fn keeps_mesh(&self, share: bool) -> bool {
        if self.is_rotation() {
            return true;
        }
        share && view::det3(self.matrix) > 0.0 && {
            let m = self.matrix;
            let col = |j: usize| [m[0][j], m[1][j], m[2][j]];
            let dot = |a: P3, b: P3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            let scale = dot(col(0), col(0)).sqrt();
            let tol = 1e-9 * scale.max(1.0);
            (dot(col(1), col(1)).sqrt() - scale).abs() <= tol
                && (dot(col(2), col(2)).sqrt() - scale).abs() <= tol
                && [(0, 1), (1, 2), (0, 2)]
                    .iter()
                    .all(|&(i, j)| dot(col(i), col(j)).abs() <= tol * scale)
        }
    }

    /// A point of the part's mesh in the view's frame.
    pub fn place(&self, p: P3) -> P3 {
        let m = self.matrix;
        [0, 1, 2].map(|i| m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2] + self.position[i])
    }

    /// A normal of the part's mesh in the view's frame (unit length).
    pub fn turn(&self, n: P3) -> P3 {
        let m = self.matrix;
        unit([0, 1, 2].map(|i| m[i][0] * n[0] + m[i][1] * n[1] + m[i][2] * n[2]))
    }
}

/// Everything the writers read, checked once.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub meshes: Vec<SceneMesh>,
    pub materials: Vec<SceneMaterial>,
    pub textures: Vec<SceneTexture>,
    /// Cutout masks as PNG, white with the holes clear.
    pub cutouts: Vec<SceneImage>,
    /// Occlusion maps, one per solid that has one.
    pub occlusions: Vec<SceneImage>,
    pub parts: Vec<ScenePart>,
    pub skipped: Vec<(String, String)>,
}

/// The look of a part without colour: brushed stainless steel.
const DEFAULT_RGB: [f64; 3] = [0.78, 0.78, 0.8];
const DEFAULT_METALNESS: f64 = 1.0;
const DEFAULT_ROUGHNESS: f64 = 0.45;

impl Scene {
    pub fn from_view(view: &View, lang: &str) -> Result<Scene, String> {
        if view.units != "mm" {
            return Err(format!("units must be mm, not {:?}", view.units));
        }
        let mut scene = Scene::default();
        let mut texture_at: HashMap<&str, usize> = HashMap::new();
        for t in &view.textures {
            let image = |i: &Option<view::Image>,
                         what: &str|
             -> Result<Option<SceneImage>, String> {
                i.as_ref()
                    .map(|i| scene_image(i).map_err(|e| format!("texture {}: {what}: {e}", t.id)))
                    .transpose()
            };
            if !(t.repeat.is_finite() && t.repeat > 0.0) {
                return Err(format!(
                    "texture {}: repeat {} is not above 0",
                    t.id, t.repeat
                ));
            }
            scene.textures.push(SceneTexture {
                id: t.id.clone(),
                base_color: image(&t.base_color, "baseColor")?,
                normal: image(&t.normal, "normal")?,
                roughness: image(&t.roughness, "roughness")?,
                repeat: t.repeat,
                rotation_deg: if t.rotation_deg.is_finite() {
                    t.rotation_deg
                } else {
                    0.0
                },
                normal_scale: if t.normal_scale.is_finite() {
                    t.normal_scale
                } else {
                    1.0
                },
                uv_mapped: t.mapping == view::TextureMapping::Uv,
                alpha_cutoff: t
                    .alpha_cutoff
                    .filter(|a| a.is_finite() && (0.0..=1.0).contains(a) && t.base_color.is_some()),
            });
            texture_at.insert(t.id.as_str(), scene.textures.len() - 1);
        }
        let uv_textures = scene.textures.iter().any(|t| t.uv_mapped);
        let mut by_solid: HashMap<&str, Option<usize>> = HashMap::new();
        for solid in &view.solids {
            let slot = match solid_mesh(solid) {
                Ok(mut mesh) => {
                    mesh.cutout = match cutout::cutout_png(solid, mesh.positions.len()) {
                        Ok(Some(png)) => {
                            scene.cutouts.push(png);
                            Some(scene.cutouts.len() - 1)
                        }
                        Ok(None) => None,
                        Err(message) => {
                            scene
                                .skipped
                                .push((format!("{} cutout", solid.id), message));
                            None
                        }
                    };
                    if mesh.cutout.is_none() && !uv_textures {
                        mesh.uvs.clear();
                    }
                    mesh.occlusion = match (&solid.occlusion, mesh.uvs1.is_empty()) {
                        (None, _) => None,
                        (Some(_), true) => {
                            scene.skipped.push((
                                format!("{} occlusion", solid.id),
                                "no uvs1 for every vertex".into(),
                            ));
                            None
                        }
                        (Some(image), false) => match scene_image(image) {
                            Ok(image) => {
                                scene.occlusions.push(image);
                                Some(scene.occlusions.len() - 1)
                            }
                            Err(message) => {
                                scene
                                    .skipped
                                    .push((format!("{} occlusion", solid.id), message));
                                None
                            }
                        },
                    };
                    if mesh.occlusion.is_none() {
                        mesh.uvs1.clear();
                    }
                    scene.meshes.push(mesh);
                    Some(scene.meshes.len() - 1)
                }
                Err(message) => {
                    scene.skipped.push((solid.id.clone(), message));
                    None
                }
            };
            by_solid.insert(solid.id.as_str(), slot);
        }

        let implicit: Vec<Part>;
        let parts: &[Part] = if view.parts.is_empty() {
            implicit = view
                .solids
                .iter()
                .map(|s| Part {
                    id: s.id.clone(),
                    solid: s.id.clone(),
                    material: String::new(),
                    thickness: 0.0,
                    color: None,
                    engrave: None,
                    metalness: None,
                    roughness: None,
                    opacity: None,
                    position: [0.0; 3],
                    rotation: [0.0; 3],
                    matrix: None,
                    name: None,
                    group: None,
                    group_name: None,
                    arrangement: None,
                    texture: None,
                    formed: None,
                    neutral: false,
                    bought: false,
                    weight: None,
                    density: None,
                })
                .collect();
            &implicit
        } else {
            &view.parts
        };

        for part in parts {
            let Some(found) = by_solid.get(part.solid.as_str()) else {
                return Err(format!("part {}: no solid {:?}", part.id, part.solid));
            };
            let Some(mesh) = *found else {
                scene.skipped.push((
                    part.id.clone(),
                    format!("solid {} has no triangle mesh", part.solid),
                ));
                continue;
            };
            if part.pose() == Pose::Other {
                scene.skipped.push((
                    part.id.clone(),
                    "matrix must be a rotation, a mirror image or a uniform scale".into(),
                ));
                continue;
            }
            let texture = match &part.texture {
                None => None,
                Some(id) => Some(
                    *texture_at
                        .get(id.as_str())
                        .ok_or_else(|| format!("part {}: no texture {id:?}", part.id))?,
                ),
            };
            // A set without images (an app that could not read them) is a plain look.
            let texture = texture.filter(|&t| {
                let set = &scene.textures[t];
                (set.base_color.is_some() || set.normal.is_some() || set.roughness.is_some())
                    && (!set.uv_mapped || !scene.meshes[mesh].uvs.is_empty())
            });
            let cutout = scene.meshes[mesh].cutout;
            let occlusion = scene.meshes[mesh].occlusion;
            let material = scene.material_for(
                part,
                if cutout.is_some() { None } else { texture },
                cutout,
                occlusion,
            )?;
            let group = part.group.as_ref().map(|g| {
                let label = name_in(&part.group_name, lang).unwrap_or_else(|| g.clone());
                (g.clone(), label)
            });
            scene.parts.push(ScenePart {
                id: part.id.clone(),
                name: name_in(&part.name, lang).unwrap_or_else(|| part.id.clone()),
                group,
                mesh,
                material,
                matrix: part.rows(),
                position: part.position,
                material_name: part.material.clone(),
                thickness: part.thickness,
            });
        }
        if scene.parts.is_empty() {
            let why = scene
                .skipped
                .first()
                .map(|(id, m)| format!(": {id}: {m}"))
                .unwrap_or_default();
            return Err(format!("no part to write{why}"));
        }
        Ok(scene)
    }

    fn material_for(
        &mut self,
        part: &Part,
        texture: Option<usize>,
        cutout: Option<usize>,
        occlusion: Option<usize>,
    ) -> Result<usize, String> {
        let unit_range = |v: Option<f64>, default: f64, what: &str| -> Result<f64, String> {
            match v {
                None => Ok(default),
                Some(x) if (0.0..=1.0).contains(&x) => Ok(x),
                Some(x) => Err(format!("part {}: {what} {x} is not in 0..1", part.id)),
            }
        };
        let look = SceneMaterial {
            name: part.material.clone(),
            rgb: part.rgb()?.unwrap_or(DEFAULT_RGB),
            metalness: unit_range(part.metalness, DEFAULT_METALNESS, "metalness")?,
            roughness: unit_range(part.roughness, DEFAULT_ROUGHNESS, "roughness")?,
            opacity: unit_range(part.opacity, 1.0, "opacity")?,
            texture,
            cutout,
            occlusion,
        };
        if let Some(i) = self.materials.iter().position(|m| *m == look) {
            return Ok(i);
        }
        self.materials.push(look);
        Ok(self.materials.len() - 1)
    }

    /// Every part's triangles in the view's frame, outward, with a facet
    /// normal: what STL and OBJ write.
    pub fn world_triangles(&self, part: &ScenePart) -> Vec<[P3; 3]> {
        let mesh = &self.meshes[part.mesh];
        let flip = part.mirrored();
        mesh.triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| part.place(mesh.positions[i as usize]));
                if flip {
                    [a, c, b]
                } else {
                    [a, b, c]
                }
            })
            .collect()
    }
}

fn solid_mesh(solid: &view::Solid) -> Result<SceneMesh, String> {
    let Some(mesh) = &solid.mesh else {
        return Err("an exact solid has no triangles; send the kernel's mesh".into());
    };
    if mesh.triangles.is_empty() {
        return Err("mesh has no triangles".into());
    }
    let n = mesh.vertices.len();
    if n > u32::MAX as usize {
        return Err("mesh has too many vertices".into());
    }
    let mut triangles = Vec::with_capacity(mesh.triangles.len());
    for t in &mesh.triangles {
        if t.iter().any(|&i| i >= n) {
            return Err(format!("triangle {t:?} points past {n} vertices"));
        }
        triangles.push(t.map(|i| i as u32));
    }
    if mesh.vertices.iter().flatten().any(|v| !v.is_finite()) {
        return Err("mesh has a vertex that is not a number".into());
    }
    // Normals are a nicety: a wrong count or a zero normal drops them all
    // and the viewer shades the facets flat.
    let normals = if mesh.normals.len() == n {
        let unit: Vec<P3> = mesh.normals.iter().map(|&v| unit(v)).collect();
        if unit
            .iter()
            .all(|v| v.iter().all(|x| x.is_finite()) && len(*v) > 0.5)
        {
            unit
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };
    let uvs = if mesh.uvs.len() == n && mesh.uvs.iter().flatten().all(|x| x.is_finite()) {
        mesh.uvs.clone()
    } else {
        Vec::new()
    };
    let uvs1 = if mesh.uvs1.len() == n && mesh.uvs1.iter().flatten().all(|x| x.is_finite()) {
        mesh.uvs1.clone()
    } else {
        Vec::new()
    };
    Ok(SceneMesh {
        positions: mesh.vertices.clone(),
        normals,
        triangles,
        uvs,
        cutout: None,
        uvs1,
        occlusion: None,
    })
}

fn scene_image(image: &view::Image) -> Result<SceneImage, String> {
    let mime = match image.mime.as_str() {
        "image/png" => "image/png",
        "image/jpeg" | "image/jpg" => "image/jpeg",
        other => return Err(format!("{other:?} is not image/png or image/jpeg")),
    };
    let data = unbase64(&image.data)?;
    let magic_ok = match mime {
        "image/png" => data.starts_with(b"\x89PNG"),
        _ => data.starts_with(&[0xFF, 0xD8]),
    };
    if !magic_ok {
        return Err(format!("data is not a {mime}"));
    }
    Ok(SceneImage { mime, data })
}

/// Standard base64 (with or without padding, whitespace ignored).
pub fn unbase64(text: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut acc = 0u32;
    let mut bits = 0;
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return Err("data is not base64".into()),
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

/// Texture coordinates in metres, box-projected in the solid's own frame
/// (millimetres, Z up) the way the app's viewer lays them after turning the
/// kernel's Z up into Y up: a face looks along its strongest normal axis.
/// `v` grows upwards (USD); glTF writes `-v`.
pub fn box_uvs(mesh: &SceneMesh) -> Vec<[f64; 2]> {
    let normals = if mesh.normals.len() == mesh.positions.len() {
        mesh.normals.clone()
    } else {
        let mut acc = vec![[0.0; 3]; mesh.positions.len()];
        for t in &mesh.triangles {
            let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
            let u = [0, 1, 2].map(|k| b[k] - a[k]);
            let w = [0, 1, 2].map(|k| c[k] - a[k]);
            let n = [
                u[1] * w[2] - u[2] * w[1],
                u[2] * w[0] - u[0] * w[2],
                u[0] * w[1] - u[1] * w[0],
            ];
            for &i in t {
                for k in 0..3 {
                    acc[i as usize][k] += n[k];
                }
            }
        }
        acc
    };
    mesh.positions
        .iter()
        .zip(&normals)
        .map(|(p, n)| {
            let [x, y, z] = p.map(|c| c / 1000.0);
            let [ax, ay, az] = n.map(f64::abs);
            if ax >= ay && ax >= az {
                [-y, z]
            } else if az >= ax && az >= ay {
                [x, -y]
            } else {
                [x, z]
            }
        })
        .collect()
}

pub fn len(v: P3) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

pub fn unit(v: P3) -> P3 {
    let l = len(v);
    if l > 0.0 {
        v.map(|x| x / l)
    } else {
        v
    }
}

/// The facet normal of a triangle, outward when it is counter-clockwise.
pub fn facet_normal(t: &[P3; 3]) -> P3 {
    let u = [0, 1, 2].map(|i| t[1][i] - t[0][i]);
    let w = [0, 1, 2].map(|i| t[2][i] - t[0][i]);
    unit([
        u[1] * w[2] - u[2] * w[1],
        u[2] * w[0] - u[0] * w[2],
        u[0] * w[1] - u[1] * w[0],
    ])
}

/// Write `view` in `options.format`.
pub fn write_mesh(view: &View, options: &Options) -> Result<MeshOut, String> {
    let scene = Scene::from_view(view, &options.lang)?;
    let files = match options.format {
        Format::Glb => vec![MeshFile {
            name: format!("{}.glb", options.name),
            mime: "model/gltf-binary",
            data: glb::write_glb(&scene, &options.name, options.share, options.quantize)?,
        }],
        Format::Stl => vec![MeshFile {
            name: format!("{}.stl", options.name),
            mime: "model/stl",
            data: stl::write_stl(&scene, &options.name),
        }],
        Format::Obj => {
            let (obj, mtl) = obj::write_obj(&scene, &options.name);
            vec![
                MeshFile {
                    name: format!("{}.obj", options.name),
                    mime: "model/obj",
                    data: obj.into_bytes(),
                },
                MeshFile {
                    name: format!("{}.mtl", options.name),
                    mime: "model/mtl",
                    data: mtl.into_bytes(),
                },
            ]
        }
        Format::Usdz => vec![MeshFile {
            name: format!("{}.usdz", options.name),
            mime: "model/vnd.usdz+zip",
            data: usdz::write_usdz(&scene, &options.name, options.anchoring, options.share)?,
        }],
    };
    Ok(MeshOut {
        files,
        skipped: scene.skipped,
    })
}

/// [`write_mesh`] from the view's JSON text and the options' JSON text.
pub fn write_mesh_json(view_json: &str, options_json: &str) -> Result<MeshOut, String> {
    let view: View = serde_json::from_str(view_json).map_err(|e| format!("view: {e}"))?;
    let options: Options =
        serde_json::from_str(options_json).map_err(|e| format!("options: {e}"))?;
    if options.name.is_empty() || options.name.contains(['/', '\\']) {
        return Err(format!(
            "options: name {:?} is not a file name",
            options.name
        ));
    }
    write_mesh(&view, &options)
}
