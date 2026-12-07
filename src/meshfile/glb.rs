//! glTF 2.0 binary (GLB).
//!
//! - One root node named after the file: scale 0.001 and Z up to Y up, so
//!   every mesh and part matrix below it stays in millimetres, Z up.
//! - Under it a node per group (the template part) of two or more parts,
//!   and under that a node per part with its name and `extras { partId,
//!   material?, thickness? }`.
//! - Every part has its own glTF mesh and its own buffers, also parts that
//!   are equal, so each one can be animated or edited on its own; with
//!   `share`, parts of the same solid and look that are only turned or moved
//!   point at one mesh (for AR, where the file has to be small). A part
//!   that is a mirror image or a scale gets its mesh baked, because not every
//!   viewer turns the faces of a negative-determinant node round.
//! - One `pbrMetallicRoughness` material per colour, metalness, roughness
//!   and opacity; a part seen through (glass) is `alphaMode: BLEND`. No
//!   compression.
//! - A part whose solid has a cutout (perforation drawn by texture) gets
//!   `TEXCOORD_0` from the solid's own UVs and its material the mask as
//!   base colour texture with `alphaMode: MASK`, double sided so the
//!   sheet's back shows through the holes; its tiling texture is left off.
//! - A part with a texture set gets `TEXCOORD_0` (box-projected metres, see
//!   [`super::box_uvs`]) and its material the colour, normal and roughness
//!   images (PNG or JPEG, embedded), tiled with `KHR_texture_transform`:
//!   the two things Scene Viewer reads besides the core.
//! - Indices are 16-bit where a mesh has fewer than 65 535 points.
//! - With `quantize`, positions are 16-bit integers over the mesh's box and
//!   normals 8-bit (`KHR_mesh_quantization`, required); a child node under
//!   the part carries the mesh and the box's scale and offset.

use std::collections::HashMap;

use serde_json::{json, Value};

use super::{box_uvs, unit, Scene, SceneImage, SceneMesh, ScenePart};
use crate::view::P3;

const ARRAY_BUFFER: u32 = 34962;
const ELEMENT_ARRAY_BUFFER: u32 = 34963;
const FLOAT: u32 = 5126;
const UNSIGNED_INT: u32 = 5125;
const UNSIGNED_SHORT: u32 = 5123;
const SHORT: u32 = 5122;
const BYTE: u32 = 5120;
const QUANTIZED: &str = "KHR_mesh_quantization";

/// The root node's matrix, column by column: x stays, y = z, z = −y, × 0.001.
const ROOT: [f64; 16] = [
    0.001, 0.0, 0.0, 0.0, //
    0.0, 0.0, -0.001, 0.0, //
    0.0, 0.001, 0.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

#[derive(Default)]
struct Builder {
    quantize: bool,
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
    meshes: Vec<Value>,
}

/// The accessors of one set of triangles.
#[derive(Clone, Copy)]
struct Geometry {
    position: usize,
    normal: Option<usize>,
    uv: Option<usize>,
    uv1: Option<usize>,
    indices: usize,
    /// A quantized mesh's scale and offset per axis (mm per step, mm).
    dequantize: Option<(P3, P3)>,
}

impl Builder {
    fn view(&mut self, bytes: &[u8], target: u32) -> usize {
        while !self.bin.len().is_multiple_of(4) {
            self.bin.push(0);
        }
        let offset = self.bin.len();
        self.bin.extend_from_slice(bytes);
        self.views.push(json!({
            "buffer": 0,
            "byteOffset": offset,
            "byteLength": bytes.len(),
            "target": target,
        }));
        self.views.len() - 1
    }

    fn strided(&mut self, bytes: &[u8], stride: usize) -> usize {
        let view = self.view(bytes, ARRAY_BUFFER);
        self.views[view]["byteStride"] = json!(stride);
        view
    }

    /// Positions as 16-bit integers over their box, padded to 8 bytes, and
    /// the scale and offset that turn them back into millimetres.
    fn quantized_positions(&mut self, values: &[P3]) -> (usize, (P3, P3)) {
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for v in values {
            for k in 0..3 {
                min[k] = min[k].min(v[k]);
                max[k] = max[k].max(v[k]);
            }
        }
        // One step for all three axes: a node scale that differs per axis would bend the normals.
        let extent = (0..3).map(|k| max[k] - min[k]).fold(0.0, f64::max);
        let step = [(extent / 65534.0).max(1e-9); 3];
        let offset = [0, 1, 2].map(|k| min[k] + 32767.0 * step[k]);
        let mut bytes = Vec::with_capacity(values.len() * 8);
        let mut qmin = [i16::MAX; 3];
        let mut qmax = [i16::MIN; 3];
        for v in values {
            for k in 0..3 {
                let q = ((v[k] - min[k]) / step[k]).round().clamp(0.0, 65534.0) as i32 - 32767;
                let q = q as i16;
                qmin[k] = qmin[k].min(q);
                qmax[k] = qmax[k].max(q);
                bytes.extend_from_slice(&q.to_le_bytes());
            }
            bytes.extend_from_slice(&0i16.to_le_bytes());
        }
        let view = self.strided(&bytes, 8);
        self.accessors.push(json!({
            "bufferView": view,
            "componentType": SHORT,
            "count": values.len(),
            "type": "VEC3",
            "min": qmin,
            "max": qmax,
        }));
        (self.accessors.len() - 1, (step, offset))
    }

    /// Unit normals as normalized 8-bit integers, padded to 4 bytes.
    fn quantized_normals(&mut self, values: &[P3]) -> usize {
        let mut bytes = Vec::with_capacity(values.len() * 4);
        for v in values {
            for x in v {
                bytes.push(((x * 127.0).round().clamp(-127.0, 127.0) as i8) as u8);
            }
            bytes.push(0);
        }
        let view = self.strided(&bytes, 4);
        self.accessors.push(json!({
            "bufferView": view,
            "componentType": BYTE,
            "normalized": true,
            "count": values.len(),
            "type": "VEC3",
        }));
        self.accessors.len() - 1
    }

    fn vec3(&mut self, values: &[P3], bounds: bool) -> usize {
        let mut bytes = Vec::with_capacity(values.len() * 12);
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for v in values {
            for (k, x) in v.iter().enumerate() {
                let f = *x as f32;
                min[k] = min[k].min(f);
                max[k] = max[k].max(f);
                bytes.extend_from_slice(&f.to_le_bytes());
            }
        }
        let view = self.view(&bytes, ARRAY_BUFFER);
        let mut a = json!({
            "bufferView": view,
            "componentType": FLOAT,
            "count": values.len(),
            "type": "VEC3",
        });
        if bounds {
            a["min"] = json!(min);
            a["max"] = json!(max);
        }
        self.accessors.push(a);
        self.accessors.len() - 1
    }

    fn vec2(&mut self, values: &[[f64; 2]]) -> usize {
        let mut bytes = Vec::with_capacity(values.len() * 8);
        for v in values {
            bytes.extend_from_slice(&(v[0] as f32).to_le_bytes());
            bytes.extend_from_slice(&(-v[1] as f32).to_le_bytes());
        }
        let view = self.view(&bytes, ARRAY_BUFFER);
        self.accessors.push(json!({
            "bufferView": view,
            "componentType": FLOAT,
            "count": values.len(),
            "type": "VEC2",
        }));
        self.accessors.len() - 1
    }

    fn image(&mut self, image: &SceneImage) -> Value {
        while !self.bin.len().is_multiple_of(4) {
            self.bin.push(0);
        }
        let offset = self.bin.len();
        self.bin.extend_from_slice(&image.data);
        self.views.push(json!({
            "buffer": 0,
            "byteOffset": offset,
            "byteLength": image.data.len(),
        }));
        json!({ "bufferView": self.views.len() - 1, "mimeType": image.mime })
    }

    fn geometry(
        &mut self,
        positions: &[P3],
        normals: &[P3],
        uvs: Option<&[[f64; 2]]>,
        uvs1: Option<&[[f64; 2]]>,
        triangles: &[[u32; 3]],
    ) -> Geometry {
        let (position, dequantize) = if self.quantize && !positions.is_empty() {
            let (accessor, transform) = self.quantized_positions(positions);
            (accessor, Some(transform))
        } else {
            (self.vec3(positions, true), None)
        };
        let normal = (!normals.is_empty()).then(|| {
            if self.quantize {
                self.quantized_normals(normals)
            } else {
                self.vec3(normals, false)
            }
        });
        let uv = uvs.map(|uvs| self.vec2(uvs));
        let uv1 = uvs1.map(|uvs| self.vec2(uvs));
        let short = positions.len() < 65535;
        let mut bytes = Vec::with_capacity(triangles.len() * if short { 6 } else { 12 });
        for t in triangles {
            for &i in t {
                if short {
                    bytes.extend_from_slice(&(i as u16).to_le_bytes());
                } else {
                    bytes.extend_from_slice(&i.to_le_bytes());
                }
            }
        }
        let view = self.view(&bytes, ELEMENT_ARRAY_BUFFER);
        self.accessors.push(json!({
            "bufferView": view,
            "componentType": if short { UNSIGNED_SHORT } else { UNSIGNED_INT },
            "count": triangles.len() * 3,
            "type": "SCALAR",
        }));
        Geometry {
            position,
            normal,
            uv,
            uv1,
            indices: self.accessors.len() - 1,
            dequantize,
        }
    }

    fn mesh(&mut self, name: &str, g: Geometry, material: usize) -> usize {
        let mut attributes = json!({ "POSITION": g.position });
        if let Some(n) = g.normal {
            attributes["NORMAL"] = json!(n);
        }
        if let Some(uv) = g.uv {
            attributes["TEXCOORD_0"] = json!(uv);
        }
        if let Some(uv) = g.uv1 {
            // glTF numbers uv sets without gaps: a mesh with only the occlusion uvs carries them as set 0 too.
            if g.uv.is_none() {
                attributes["TEXCOORD_0"] = json!(uv);
            }
            attributes["TEXCOORD_1"] = json!(uv);
        }
        self.meshes.push(json!({
            "name": name,
            "primitives": [{
                "attributes": attributes,
                "indices": g.indices,
                "material": material,
                "mode": 4,
            }],
        }));
        self.meshes.len() - 1
    }
}

/// `mesh` under the part's matrix (no translation), outward again when the
/// matrix mirrors.
fn baked(mesh: &SceneMesh, part: &ScenePart) -> (Vec<P3>, Vec<P3>, Vec<[u32; 3]>) {
    let m = part.matrix;
    let lin = |p: P3| [0, 1, 2].map(|i| m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2]);
    let positions = mesh.positions.iter().map(|&p| lin(p)).collect();
    let normals = mesh.normals.iter().map(|&n| unit(lin(n))).collect();
    let triangles = if part.mirrored() {
        mesh.triangles.iter().map(|t| [t[0], t[2], t[1]]).collect()
    } else {
        mesh.triangles.clone()
    };
    (positions, normals, triangles)
}

/// A node's matrix, column by column, from a rotation and a translation.
fn node_matrix(m: [P3; 3], t: P3) -> Vec<f64> {
    vec![
        m[0][0], m[1][0], m[2][0], 0.0, //
        m[0][1], m[1][1], m[2][1], 0.0, //
        m[0][2], m[1][2], m[2][2], 0.0, //
        t[0], t[1], t[2], 1.0,
    ]
}

const IDENTITY: [P3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

fn is_identity(m: [P3; 3], t: P3) -> bool {
    t.iter().all(|x| x.abs() < 1e-12)
        && (0..3).all(|i| (0..3).all(|j| (m[i][j] - IDENTITY[i][j]).abs() < 1e-12))
}

pub fn write_glb(
    scene: &Scene,
    name: &str,
    share: bool,
    quantize: bool,
) -> Result<Vec<u8>, String> {
    let mut b = Builder {
        quantize,
        ..Builder::default()
    };
    let mut images: Vec<Value> = Vec::new();
    let mut textures: Vec<Value> = Vec::new();
    let mut texture_of = |b: &mut Builder, image: &SceneImage, sampler: usize| -> usize {
        images.push(b.image(image));
        textures.push(json!({ "sampler": sampler, "source": images.len() - 1 }));
        textures.len() - 1
    };
    let mut set_textures: Vec<[Option<usize>; 3]> = Vec::new();
    for (i, t) in scene.textures.iter().enumerate() {
        if !scene.materials.iter().any(|m| m.texture == Some(i)) {
            set_textures.push([None; 3]);
            continue;
        }
        set_textures.push([
            t.base_color.as_ref().map(|i| texture_of(&mut b, i, 0)),
            t.normal.as_ref().map(|i| texture_of(&mut b, i, 0)),
            t.roughness.as_ref().map(|i| texture_of(&mut b, i, 0)),
        ]);
    }

    let cutout_textures: Vec<Option<usize>> = scene
        .cutouts
        .iter()
        .enumerate()
        .map(|(c, image)| {
            scene
                .materials
                .iter()
                .any(|m| m.cutout == Some(c))
                .then(|| texture_of(&mut b, image, 1))
        })
        .collect();

    let occlusion_textures: Vec<Option<usize>> = scene
        .occlusions
        .iter()
        .enumerate()
        .map(|(o, image)| {
            scene
                .materials
                .iter()
                .any(|m| m.occlusion == Some(o))
                .then(|| texture_of(&mut b, image, 1))
        })
        .collect();

    let materials: Vec<Value> = scene
        .materials
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let label = if m.name.is_empty() {
                format!("material {}", i + 1)
            } else {
                m.name.clone()
            };
            let mut material = json!({
                "name": label,
                "pbrMetallicRoughness": {
                    "baseColorFactor": [m.rgb[0], m.rgb[1], m.rgb[2], if m.cutout.is_some() { 1.0 } else { m.opacity }],
                    "metallicFactor": m.metalness,
                    "roughnessFactor": m.roughness,
                },
            });
            if let Some(index) = m.cutout.and_then(|c| cutout_textures[c]) {
                material["pbrMetallicRoughness"]["baseColorTexture"] = json!({ "index": index });
                material["alphaMode"] = json!("MASK");
                material["alphaCutoff"] = json!(0.5);
                material["doubleSided"] = json!(true);
            } else if m.opacity < 1.0 {
                material["alphaMode"] = json!("BLEND");
            }
            if let Some(index) = m.occlusion.and_then(|o| occlusion_textures[o]) {
                material["occlusionTexture"] = json!({ "index": index, "texCoord": 1 });
            }
            if let Some(t) = m.texture {
                let set = &scene.textures[t];
                let info = |index: usize| {
                    if set.uv_mapped {
                        return json!({ "index": index });
                    }
                    json!({
                        "index": index,
                        "extensions": { "KHR_texture_transform": {
                            "scale": [set.repeat, set.repeat],
                            "rotation": -set.rotation_deg.to_radians(),
                        } },
                    })
                };
                if let Some(cutoff) = set.alpha_cutoff {
                    material["alphaMode"] = json!("MASK");
                    material["alphaCutoff"] = json!(cutoff);
                    material["doubleSided"] = json!(true);
                }
                let [color, normal, rough] = set_textures[t];
                if let Some(i) = color {
                    material["pbrMetallicRoughness"]["baseColorTexture"] = info(i);
                }
                if let Some(i) = rough {
                    material["pbrMetallicRoughness"]["metallicRoughnessTexture"] = info(i);
                }
                if let Some(i) = normal {
                    let mut n = info(i);
                    n["scale"] = json!(set.normal_scale);
                    material["normalTexture"] = n;
                }
            }
            material
        })
        .collect();

    let mut nodes: Vec<Value> = vec![json!({ "name": name, "matrix": ROOT, "children": [] })];
    let mut group_node: HashMap<&str, usize> = HashMap::new();
    let mut group_size: HashMap<&str, usize> = HashMap::new();
    for part in &scene.parts {
        if let Some((id, _)) = &part.group {
            *group_size.entry(id.as_str()).or_default() += 1;
        }
    }
    let mut uvs_of: HashMap<usize, Vec<[f64; 2]>> = HashMap::new();
    // The mesh of a solid and look: its uvs follow from the two.
    let mut shared: HashMap<(usize, usize), usize> = HashMap::new();
    let mut dequantize_of: HashMap<usize, (P3, P3)> = HashMap::new();
    for part in &scene.parts {
        let look = &scene.materials[part.material];
        let own_uvs =
            look.cutout.is_some() || look.texture.is_some_and(|t| scene.textures[t].uv_mapped);
        let uvs = if own_uvs {
            // `vec2` turns v over for the tiling textures; a mask's and a mesh's own v already count rows down.
            Some(
                scene.meshes[part.mesh]
                    .uvs
                    .iter()
                    .map(|uv| [uv[0], -uv[1]])
                    .collect(),
            )
        } else {
            look.texture.map(|_| {
                uvs_of
                    .entry(part.mesh)
                    .or_insert_with(|| box_uvs(&scene.meshes[part.mesh]))
                    .clone()
            })
        };
        let uvs = uvs.as_deref();
        let uvs1: Option<Vec<[f64; 2]>> = look.occlusion.map(|_| {
            scene.meshes[part.mesh]
                .uvs1
                .iter()
                .map(|uv| [uv[0], -uv[1]])
                .collect()
        });
        let uvs1 = uvs1.as_deref();
        let (mesh, matrix, position) = if part.keeps_mesh(share) {
            let key = (part.mesh, part.material);
            let mesh = match shared.get(&key) {
                Some(&mesh) if share => mesh,
                _ => {
                    let m = &scene.meshes[part.mesh];
                    let geometry = b.geometry(&m.positions, &m.normals, uvs, uvs1, &m.triangles);
                    let mesh = b.mesh(&part.name, geometry, part.material);
                    if let Some(d) = geometry.dequantize {
                        dequantize_of.insert(mesh, d);
                    }
                    shared.insert(key, mesh);
                    mesh
                }
            };
            (mesh, part.matrix, part.position)
        } else {
            let (p, n, t) = baked(&scene.meshes[part.mesh], part);
            let geometry = b.geometry(&p, &n, uvs, uvs1, &t);
            let mesh = b.mesh(&part.name, geometry, part.material);
            if let Some(d) = geometry.dequantize {
                dequantize_of.insert(mesh, d);
            }
            (mesh, IDENTITY, part.position)
        };

        let mut extras = json!({ "partId": part.id });
        if !part.material_name.is_empty() {
            extras["material"] = json!(part.material_name);
        }
        if part.thickness > 0.0 {
            extras["thickness"] = json!(part.thickness);
        }
        let mut node = json!({ "name": part.name, "extras": extras });
        if !is_identity(matrix, position) {
            node["matrix"] = json!(node_matrix(matrix, position));
        }
        let index = match dequantize_of.get(&mesh) {
            None => {
                node["mesh"] = json!(mesh);
                nodes.push(node);
                nodes.len() - 1
            }
            Some(&(step, offset)) => {
                nodes.push(json!({ "mesh": mesh, "scale": step, "translation": offset }));
                node["children"] = json!([nodes.len() - 1]);
                nodes.push(node);
                nodes.len() - 1
            }
        };

        // A group of one part is that part: no node of its own.
        let group = part
            .group
            .as_ref()
            .filter(|(id, _)| group_size[id.as_str()] > 1);
        let parent = match group {
            None => 0,
            Some((id, label)) => *group_node.entry(id.as_str()).or_insert_with(|| {
                nodes.push(json!({ "name": label, "children": [], "extras": { "group": id } }));
                let g = nodes.len() - 1;
                push_child(&mut nodes[0], g);
                g
            }),
        };
        push_child(&mut nodes[parent], index);
    }

    while !b.bin.len().is_multiple_of(4) {
        b.bin.push(0);
    }
    let mut doc = json!({
        "asset": {
            "version": "2.0",
            "generator": concat!("Kubuz data exchange ", env!("CARGO_PKG_VERSION")),
        },
        "scene": 0,
        "scenes": [{ "name": name, "nodes": [0] }],
        "nodes": nodes,
        "meshes": b.meshes,
        "materials": materials,
        "accessors": b.accessors,
        "bufferViews": b.views,
        "buffers": [{ "byteLength": b.bin.len() }],
    });
    if !textures.is_empty() {
        doc["images"] = json!(images);
        doc["textures"] = json!(textures);
        // A cutout mask has no mipmaps: a mip level averages holes and web above the cutoff.
        doc["samplers"] = json!([
            { "magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497 },
            { "magFilter": 9729, "minFilter": 9729, "wrapS": 33071, "wrapT": 33071 },
        ]);
        if scene
            .materials
            .iter()
            .any(|m| m.texture.is_some_and(|t| !scene.textures[t].uv_mapped))
        {
            doc["extensionsUsed"] = json!(["KHR_texture_transform"]);
        }
    }
    if !dequantize_of.is_empty() {
        let mut used = doc["extensionsUsed"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        used.push(json!(QUANTIZED));
        doc["extensionsUsed"] = json!(used);
        doc["extensionsRequired"] = json!([QUANTIZED]);
    }
    let mut text = serde_json::to_vec(&doc).map_err(|e| e.to_string())?;
    while !text.len().is_multiple_of(4) {
        text.push(b' ');
    }

    let total = 12 + 8 + text.len() + 8 + b.bin.len();
    let total = u32::try_from(total).map_err(|_| "model is over 4 GB".to_string())?;
    let mut out = Vec::with_capacity(total as usize);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&total.to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&text);
    out.extend_from_slice(&(b.bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&b.bin);
    Ok(out)
}

fn push_child(node: &mut Value, child: usize) {
    if let Some(children) = node["children"].as_array_mut() {
        children.push(json!(child));
    }
}
