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

use std::collections::HashMap;

use serde_json::{json, Value};

use super::{box_uvs, unit, Scene, SceneImage, SceneMesh, ScenePart};
use crate::view::P3;

const ARRAY_BUFFER: u32 = 34962;
const ELEMENT_ARRAY_BUFFER: u32 = 34963;
const FLOAT: u32 = 5126;
const UNSIGNED_INT: u32 = 5125;

/// The root node's matrix, column by column: x stays, y = z, z = −y, × 0.001.
const ROOT: [f64; 16] = [
    0.001, 0.0, 0.0, 0.0, //
    0.0, 0.0, -0.001, 0.0, //
    0.0, 0.001, 0.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

#[derive(Default)]
struct Builder {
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
    indices: usize,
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
        triangles: &[[u32; 3]],
    ) -> Geometry {
        let position = self.vec3(positions, true);
        let normal = (!normals.is_empty()).then(|| self.vec3(normals, false));
        let uv = uvs.map(|uvs| self.vec2(uvs));
        let mut bytes = Vec::with_capacity(triangles.len() * 12);
        for t in triangles {
            for i in t {
                bytes.extend_from_slice(&i.to_le_bytes());
            }
        }
        let view = self.view(&bytes, ELEMENT_ARRAY_BUFFER);
        self.accessors.push(json!({
            "bufferView": view,
            "componentType": UNSIGNED_INT,
            "count": triangles.len() * 3,
            "type": "SCALAR",
        }));
        Geometry {
            position,
            normal,
            uv,
            indices: self.accessors.len() - 1,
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

pub fn write_glb(scene: &Scene, name: &str, share: bool) -> Result<Vec<u8>, String> {
    let mut b = Builder::default();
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
            if let Some(t) = m.texture {
                let set = &scene.textures[t];
                let info = |index: usize| {
                    json!({
                        "index": index,
                        "extensions": { "KHR_texture_transform": {
                            "scale": [set.repeat, set.repeat],
                            "rotation": -set.rotation_deg.to_radians(),
                        } },
                    })
                };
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
    for part in &scene.parts {
        let look = &scene.materials[part.material];
        let uvs = if look.cutout.is_some() {
            // `vec2` turns v over for the tiling textures; a mask's v already counts rows down.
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
        let (mesh, matrix, position) = if part.keeps_mesh(share) {
            let key = (part.mesh, part.material);
            let mesh = match shared.get(&key) {
                Some(&mesh) if share => mesh,
                _ => {
                    let m = &scene.meshes[part.mesh];
                    let geometry = b.geometry(&m.positions, &m.normals, uvs, &m.triangles);
                    let mesh = b.mesh(&part.name, geometry, part.material);
                    shared.insert(key, mesh);
                    mesh
                }
            };
            (mesh, part.matrix, part.position)
        } else {
            let (p, n, t) = baked(&scene.meshes[part.mesh], part);
            let geometry = b.geometry(&p, &n, uvs, &t);
            (
                b.mesh(&part.name, geometry, part.material),
                IDENTITY,
                part.position,
            )
        };

        let mut extras = json!({ "partId": part.id });
        if !part.material_name.is_empty() {
            extras["material"] = json!(part.material_name);
        }
        if part.thickness > 0.0 {
            extras["thickness"] = json!(part.thickness);
        }
        let mut node = json!({ "name": part.name, "mesh": mesh, "extras": extras });
        if !is_identity(matrix, position) {
            node["matrix"] = json!(node_matrix(matrix, position));
        }
        nodes.push(node);
        let index = nodes.len() - 1;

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
        if scene.materials.iter().any(|m| m.texture.is_some()) {
            doc["extensionsUsed"] = json!(["KHR_texture_transform"]);
        }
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
