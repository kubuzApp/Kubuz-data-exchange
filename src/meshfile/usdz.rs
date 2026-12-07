//! USDZ: the file Apple's AR Quick Look opens ("view in your room" on an
//! iPhone or iPad), and what Vision Pro, Keynote and Reality Composer read.
//!
//! A USDZ is a zip without compression whose first file is the scene. Here
//! that is one text layer, `model.usda`:
//!
//! - Metres, Y up, like GLB: one root `Xform` named after the file scales by
//!   0.001 and turns Z up into Y up, so every mesh and part matrix below it
//!   stays in millimetres, Z up. A model so stands in a room at its true size.
//! - Under it an `Xform` per group (the template part) of two or more parts,
//!   and under that an `Xform` per part with one `Mesh`. The same tree as
//!   GLB.
//! - Every part has its own mesh, also parts that are equal: no instances and
//!   no references, so each one can be animated or edited on its own. With
//!   `share`, a mesh that two or more parts of the same look use only turned
//!   or moved is written once, in the abstract `class Scope "Prototypes"`
//!   under the root, and each part's `Geometry` references it (for AR, where
//!   the file has to be small). A part
//!   that is a mirror image or a scale gets its mesh baked, as in GLB.
//! - One `UsdPreviewSurface` material per colour, metalness, roughness and
//!   opacity (glass). A part with a texture set gets `primvars:st`
//!   (box-projected metres, see [`super::box_uvs`]) and its material reads
//!   the colour, normal and roughness images through `UsdUVTexture`, tiled
//!   by one `UsdTransform2d`; the images are files of the zip under
//!   `textures/`.
//! - With `anchoring`, the root says where AR Quick Look puts the product:
//!   on a horizontal plane (floor) or a vertical one (wall), as Apple's
//!   `Preliminary_AnchoringAPI`. The writer does not move or turn the
//!   model for it: the app hands the product over standing where it should.
//! - Prim names are ASCII identifiers, unique among their siblings; the name
//!   as the app shows it is in `customData { name, partId, material?,
//!   thickness?, group? }`.
//!
//! The zip follows the USDZ rules: stored, not compressed, and the data of
//! every file starts on a multiple of 64 bytes. Its date is fixed, so equal
//! input gives equal bytes.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use super::{box_uvs, unit, Anchoring, Scene, SceneImage, SceneMesh, ScenePart, SceneTexture};
use crate::view::P3;

/// The scene's name inside the zip.
pub const LAYER: &str = "model.usda";

/// Rows of the root transform (USD writes a point as a row): x stays,
/// y = z, z = −y, × 0.001.
const ROOT: [[f64; 4]; 4] = [
    [0.001, 0.0, 0.0, 0.0],
    [0.0, 0.0, -0.001, 0.0],
    [0.0, 0.001, 0.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

const IDENTITY: [P3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// A prim name: ASCII letters, digits and `_`, not starting with a digit.
pub fn identifier(s: &str, fallback: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in s.trim().chars() {
        if c.is_ascii_alphanumeric() {
            if gap && !out.is_empty() {
                out.push('_');
            }
            gap = false;
            out.push(c);
        } else {
            gap = true;
        }
    }
    if out.is_empty() {
        return fallback.to_string();
    }
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, '_');
    }
    out
}

/// `wanted`, or `wanted_2`, `wanted_3`… when a sibling has it already.
fn unique(used: &mut HashSet<String>, wanted: String) -> String {
    if used.insert(wanted.clone()) {
        return wanted;
    }
    let mut n = 2;
    loop {
        let next = format!("{wanted}_{n}");
        if used.insert(next.clone()) {
            return next;
        }
        n += 1;
    }
}

/// A string between double quotes.
fn quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A coordinate with at most `decimals` decimals, without trailing zeros.
fn number(x: f64, decimals: usize) -> String {
    let mut s = format!("{x:.decimals$}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" {
        s = "0".into();
    }
    s
}

fn triples(values: &[P3], decimals: usize) -> String {
    let mut s = String::with_capacity(values.len() * 24);
    for (i, v) in values.iter().enumerate() {
        if i > 0 {
            s.push_str(", ");
        }
        let _ = write!(
            s,
            "({}, {}, {})",
            number(v[0], decimals),
            number(v[1], decimals),
            number(v[2], decimals)
        );
    }
    s
}

fn rows(m: [[f64; 4]; 4]) -> String {
    let row = |r: [f64; 4]| format!("({}, {}, {}, {})", r[0], r[1], r[2], r[3]);
    format!(
        "( {}, {}, {}, {} )",
        row(m[0]),
        row(m[1]),
        row(m[2]),
        row(m[3])
    )
}

/// The rows of a part's transform: its matrix transposed, then where it
/// stands.
fn part_rows(m: [P3; 3], t: P3) -> [[f64; 4]; 4] {
    [
        [m[0][0], m[1][0], m[2][0], 0.0],
        [m[0][1], m[1][1], m[2][1], 0.0],
        [m[0][2], m[1][2], m[2][2], 0.0],
        [t[0], t[1], t[2], 1.0],
    ]
}

fn is_identity(m: [P3; 3], t: P3) -> bool {
    t.iter().all(|x| x.abs() < 1e-12)
        && (0..3).all(|i| (0..3).all(|j| (m[i][j] - IDENTITY[i][j]).abs() < 1e-12))
}

/// `mesh` under the part's matrix (no translation), outward again when the
/// matrix mirrors.
fn baked(mesh: &SceneMesh, part: &ScenePart) -> SceneMesh {
    let m = part.matrix;
    let lin = |p: P3| [0, 1, 2].map(|i| m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2]);
    SceneMesh {
        positions: mesh.positions.iter().map(|&p| lin(p)).collect(),
        normals: mesh.normals.iter().map(|&n| unit(lin(n))).collect(),
        triangles: if part.mirrored() {
            mesh.triangles.iter().map(|t| [t[0], t[2], t[1]]).collect()
        } else {
            mesh.triangles.clone()
        },
        uvs: mesh.uvs.clone(),
        cutout: mesh.cutout,
        uvs1: mesh.uvs1.clone(),
        occlusion: mesh.occlusion,
    }
}

fn write_xform_op(out: &mut String, pad: &str, m: [[f64; 4]; 4]) {
    let _ = writeln!(out, "{pad}matrix4d xformOp:transform = {}", rows(m));
    let _ = writeln!(
        out,
        "{pad}uniform token[] xformOpOrder = [\"xformOp:transform\"]"
    );
}

fn write_mesh(
    out: &mut String,
    pad: &str,
    prim: &str,
    mesh: &SceneMesh,
    uvs: Option<&[[f64; 2]]>,
    material: &str,
) {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for p in &mesh.positions {
        for k in 0..3 {
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
    }
    let _ = writeln!(out, "{pad}def Mesh \"{prim}\" (");
    let _ = writeln!(
        out,
        "{pad}    prepend apiSchemas = [\"MaterialBindingAPI\"]"
    );
    let _ = writeln!(out, "{pad})");
    let _ = writeln!(out, "{pad}{{");
    let _ = writeln!(
        out,
        "{pad}    float3[] extent = [{}]",
        triples(&[min, max], 4)
    );
    let counts = vec!["3"; mesh.triangles.len()].join(", ");
    let _ = writeln!(out, "{pad}    int[] faceVertexCounts = [{counts}]");
    let mut indices = String::with_capacity(mesh.triangles.len() * 18);
    for (i, t) in mesh.triangles.iter().enumerate() {
        if i > 0 {
            indices.push_str(", ");
        }
        let _ = write!(indices, "{}, {}, {}", t[0], t[1], t[2]);
    }
    let _ = writeln!(out, "{pad}    int[] faceVertexIndices = [{indices}]");
    let _ = writeln!(out, "{pad}    rel material:binding = <{material}>");
    if !mesh.normals.is_empty() {
        let _ = writeln!(
            out,
            "{pad}    normal3f[] normals = [{}] (",
            triples(&mesh.normals, 4)
        );
        let _ = writeln!(out, "{pad}        interpolation = \"vertex\"");
        let _ = writeln!(out, "{pad}    )");
    }
    let _ = writeln!(
        out,
        "{pad}    point3f[] points = [{}]",
        triples(&mesh.positions, 4)
    );
    if let Some(uvs) = uvs {
        let mut st = String::with_capacity(uvs.len() * 20);
        for (i, uv) in uvs.iter().enumerate() {
            if i > 0 {
                st.push_str(", ");
            }
            let _ = write!(st, "({}, {})", number(uv[0], 5), number(uv[1], 5));
        }
        let _ = writeln!(out, "{pad}    texCoord2f[] primvars:st = [{st}] (");
        let _ = writeln!(out, "{pad}        interpolation = \"vertex\"");
        let _ = writeln!(out, "{pad}    )");
    }
    if !mesh.uvs1.is_empty() {
        let mut st = String::with_capacity(mesh.uvs1.len() * 20);
        for (i, uv) in mesh.uvs1.iter().enumerate() {
            if i > 0 {
                st.push_str(", ");
            }
            let _ = write!(st, "({}, {})", number(uv[0], 5), number(1.0 - uv[1], 5));
        }
        let _ = writeln!(out, "{pad}    texCoord2f[] primvars:st1 = [{st}] (");
        let _ = writeln!(out, "{pad}        interpolation = \"vertex\"");
        let _ = writeln!(out, "{pad}    )");
    }
    let _ = writeln!(out, "{pad}    uniform token subdivisionScheme = \"none\"");
    let _ = writeln!(out, "{pad}}}");
}

/// The st of a part's mesh: the mask's own uvs, box-projected metres for a
/// texture set, or none.
fn part_uvs(scene: &Scene, part: &ScenePart) -> Option<Vec<[f64; 2]>> {
    let look = &scene.materials[part.material];
    // USD reads st from the bottom of an image, glTF and the mask from the top.
    if look.cutout.is_some() {
        Some(
            scene.meshes[part.mesh]
                .uvs
                .iter()
                .map(|uv| [uv[0], 1.0 - uv[1]])
                .collect(),
        )
    } else {
        look.texture.map(|t| {
            let mesh = &scene.meshes[part.mesh];
            if scene.textures[t].uv_mapped {
                mesh.uvs.iter().map(|uv| [uv[0], 1.0 - uv[1]]).collect()
            } else {
                box_uvs(mesh)
            }
        })
    }
}

/// The prototypes of `share`: per solid and look used by two or more parts
/// that are only turned or moved, the prim name under `Prototypes`.
fn prototypes(scene: &Scene, share: bool) -> Vec<((usize, usize), String)> {
    if !share {
        return Vec::new();
    }
    let mut count: HashMap<(usize, usize), usize> = HashMap::new();
    let mut order: Vec<(usize, usize)> = Vec::new();
    for part in scene.parts.iter().filter(|part| part.keeps_mesh(true)) {
        let seen = count.entry((part.mesh, part.material)).or_default();
        if *seen == 0 {
            order.push((part.mesh, part.material));
        }
        *seen += 1;
    }
    order
        .into_iter()
        .filter(|key| count[key] > 1)
        .enumerate()
        .map(|(i, key)| (key, format!("Shape_{i}")))
        .collect()
}

/// How a part's mesh is written: its material, and with `share` the
/// prototype it references, if any.
struct PartMesh<'a> {
    material: &'a str,
    prototype: Option<&'a str>,
    share: bool,
}

fn write_part(
    out: &mut String,
    pad: &str,
    prim: &str,
    scene: &Scene,
    part: &ScenePart,
    how: PartMesh,
) {
    let PartMesh {
        material,
        prototype,
        share,
    } = how;
    let uvs = if prototype.is_some() {
        None
    } else {
        part_uvs(scene, part)
    };
    let own;
    let (mesh, matrix) = if part.keeps_mesh(share) {
        (&scene.meshes[part.mesh], part.matrix)
    } else {
        own = baked(&scene.meshes[part.mesh], part);
        (&own, IDENTITY)
    };
    let _ = writeln!(out, "{pad}def Xform \"{prim}\" (");
    let _ = writeln!(out, "{pad}    customData = {{");
    let _ = writeln!(out, "{pad}        string name = {}", quoted(&part.name));
    let _ = writeln!(out, "{pad}        string partId = {}", quoted(&part.id));
    if !part.material_name.is_empty() {
        let _ = writeln!(
            out,
            "{pad}        string material = {}",
            quoted(&part.material_name)
        );
    }
    if part.thickness > 0.0 {
        let _ = writeln!(out, "{pad}        double thickness = {}", part.thickness);
    }
    let _ = writeln!(out, "{pad}    }}");
    let _ = writeln!(out, "{pad})");
    let _ = writeln!(out, "{pad}{{");
    let inner = format!("{pad}    ");
    if !is_identity(matrix, part.position) {
        write_xform_op(out, &inner, part_rows(matrix, part.position));
        out.push('\n');
    }
    match prototype {
        Some(path) => {
            let _ = writeln!(out, "{inner}def Mesh \"Geometry\" (");
            let _ = writeln!(out, "{inner}    prepend references = <{path}>");
            let _ = writeln!(out, "{inner})");
            let _ = writeln!(out, "{inner}{{");
            let _ = writeln!(out, "{inner}}}");
        }
        None => write_mesh(out, &inner, "Geometry", mesh, uvs.as_deref(), material),
    }
    let _ = writeln!(out, "{pad}}}");
}

/// The scene as USD text.
pub fn write_usda(scene: &Scene, name: &str, anchoring: Option<Anchoring>, share: bool) -> String {
    let root = identifier(name, "Model");
    let mut out = String::new();
    out.push_str("#usda 1.0\n(\n");
    let _ = writeln!(out, "    customLayerData = {{");
    let _ = writeln!(
        out,
        "        string creator = {}",
        quoted(concat!("Kubuz data exchange ", env!("CARGO_PKG_VERSION")))
    );
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    defaultPrim = \"{root}\"");
    out.push_str("    metersPerUnit = 1\n    upAxis = \"Y\"\n)\n\n");

    let _ = writeln!(out, "def Xform \"{root}\" (");
    let _ = writeln!(out, "    customData = {{");
    let _ = writeln!(out, "        string name = {}", quoted(name));
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    kind = \"component\"");
    if anchoring.is_some() {
        let _ = writeln!(
            out,
            "    prepend apiSchemas = [\"Preliminary_AnchoringAPI\"]"
        );
    }
    let _ = writeln!(out, ")");
    let _ = writeln!(out, "{{");
    if let Some(anchoring) = anchoring {
        let alignment = match anchoring {
            Anchoring::Floor => "horizontal",
            Anchoring::Wall => "vertical",
        };
        let _ = writeln!(
            out,
            "    uniform token preliminary:anchoring:type = \"plane\""
        );
        let _ = writeln!(
            out,
            "    uniform token preliminary:planeAnchoring:alignment = \"{alignment}\""
        );
    }
    write_xform_op(&mut out, "    ", ROOT);
    out.push('\n');

    let material_paths: Vec<String> = (0..scene.materials.len())
        .map(|i| format!("/{root}/Materials/m{}", i + 1))
        .collect();
    out.push_str("    def Scope \"Materials\"\n    {\n");
    for (i, m) in scene.materials.iter().enumerate() {
        let path = &material_paths[i];
        if m.name.is_empty() {
            let _ = writeln!(out, "        def Material \"m{}\"", i + 1);
        } else {
            let _ = writeln!(out, "        def Material \"m{}\" (", i + 1);
            let _ = writeln!(out, "            customData = {{");
            let _ = writeln!(out, "                string name = {}", quoted(&m.name));
            let _ = writeln!(out, "            }}");
            let _ = writeln!(out, "        )");
        }
        let _ = writeln!(out, "        {{");
        let _ = writeln!(
            out,
            "            token outputs:surface.connect = <{path}/Surface.outputs:surface>"
        );
        out.push('\n');
        let _ = writeln!(out, "            def Shader \"Surface\"");
        let _ = writeln!(out, "            {{");
        let _ = writeln!(
            out,
            "                uniform token info:id = \"UsdPreviewSurface\""
        );
        let set = m.texture.map(|t| (t, &scene.textures[t]));
        let rgb = format!(
            "({}, {}, {})",
            number(m.rgb[0], 6),
            number(m.rgb[1], 6),
            number(m.rgb[2], 6)
        );
        match set.filter(|(_, t)| t.base_color.is_some()) {
            Some(_) => {
                let _ = writeln!(
                    out,
                    "                color3f inputs:diffuseColor.connect = <{path}/Color.outputs:rgb>"
                );
            }
            None => {
                let _ = writeln!(out, "                color3f inputs:diffuseColor = {rgb}");
            }
        }
        let _ = writeln!(
            out,
            "                float inputs:metallic = {}",
            number(m.metalness, 6)
        );
        match set.filter(|(_, t)| t.roughness.is_some()) {
            Some(_) => {
                let _ = writeln!(
                    out,
                    "                float inputs:roughness.connect = <{path}/Roughness.outputs:g>"
                );
            }
            None => {
                let _ = writeln!(
                    out,
                    "                float inputs:roughness = {}",
                    number(m.roughness, 6)
                );
            }
        }
        if set.is_some_and(|(_, t)| t.normal.is_some()) {
            let _ = writeln!(
                out,
                "                normal3f inputs:normal.connect = <{path}/Normal.outputs:rgb>"
            );
        }
        if m.occlusion.is_some() {
            let _ = writeln!(
                out,
                "                float inputs:occlusion.connect = <{path}/Occlusion.outputs:r>"
            );
        }
        if let Some(c) = m.cutout {
            let _ = writeln!(
                out,
                "                float inputs:opacity.connect = <{path}/Cutout.outputs:a>"
            );
            let _ = writeln!(out, "                float inputs:opacityThreshold = 0.5");
            let _ = writeln!(out, "                token outputs:surface");
            let _ = writeln!(out, "            }}");
            write_cutout_shaders(&mut out, path, c);
        } else if let Some(cutoff) = set.and_then(|(_, t)| t.alpha_cutoff) {
            let _ = writeln!(
                out,
                "                float inputs:opacity.connect = <{path}/Color.outputs:a>"
            );
            let _ = writeln!(
                out,
                "                float inputs:opacityThreshold = {}",
                number(cutoff, 6)
            );
            let _ = writeln!(out, "                token outputs:surface");
            let _ = writeln!(out, "            }}");
        } else {
            if m.opacity < 1.0 {
                let _ = writeln!(
                    out,
                    "                float inputs:opacity = {}",
                    number(m.opacity, 6)
                );
            }
            let _ = writeln!(out, "                token outputs:surface");
            let _ = writeln!(out, "            }}");
        }
        if let Some((t, set)) = set {
            write_texture_shaders(&mut out, path, t, set, m);
        }
        if let Some(o) = m.occlusion {
            write_occlusion_shaders(&mut out, path, &occlusion_file(o, &scene.occlusions[o]));
        }
        let _ = writeln!(out, "        }}");
    }
    out.push_str("    }\n");

    let mut group_size: HashMap<&str, usize> = HashMap::new();
    for part in &scene.parts {
        if let Some((id, _)) = &part.group {
            *group_size.entry(id.as_str()).or_default() += 1;
        }
    }
    // The root's children in the order of their first part: a part, or a
    // group with its parts.
    enum Child<'a> {
        Part(&'a ScenePart),
        Group(&'a str, &'a str, Vec<&'a ScenePart>),
    }
    let mut children: Vec<Child> = Vec::new();
    let mut group_at: HashMap<&str, usize> = HashMap::new();
    for part in &scene.parts {
        match part
            .group
            .as_ref()
            .filter(|(id, _)| group_size[id.as_str()] > 1)
        {
            None => children.push(Child::Part(part)),
            Some((id, label)) => {
                let at = *group_at.entry(id.as_str()).or_insert_with(|| {
                    children.push(Child::Group(id, label, Vec::new()));
                    children.len() - 1
                });
                if let Child::Group(_, _, parts) = &mut children[at] {
                    parts.push(part);
                }
            }
        }
    }

    let shapes = prototypes(scene, share);
    let prototype_of: HashMap<(usize, usize), String> = shapes
        .iter()
        .map(|(key, prim)| (*key, format!("/{root}/Prototypes/{prim}")))
        .collect();
    if !shapes.is_empty() {
        out.push_str("\n    class Scope \"Prototypes\"\n    {\n");
        for (i, ((mesh, material), prim)) in shapes.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            let part = scene
                .parts
                .iter()
                .find(|part| part.mesh == *mesh && part.material == *material)
                .expect("a prototype has a part");
            let uvs = part_uvs(scene, part);
            write_mesh(
                &mut out,
                "        ",
                prim,
                &scene.meshes[*mesh],
                uvs.as_deref(),
                &material_paths[*material],
            );
        }
        out.push_str("    }\n");
    }
    let prototype = |part: &ScenePart| -> Option<&str> {
        if !part.keeps_mesh(share) {
            return None;
        }
        prototype_of
            .get(&(part.mesh, part.material))
            .map(String::as_str)
    };

    let mut used: HashSet<String> =
        HashSet::from(["Materials".to_string(), "Prototypes".to_string()]);
    for child in &children {
        out.push('\n');
        match child {
            Child::Part(part) => {
                let prim = unique(&mut used, identifier(&part.name, "Part"));
                write_part(
                    &mut out,
                    "    ",
                    &prim,
                    scene,
                    part,
                    PartMesh {
                        material: &material_paths[part.material],
                        prototype: prototype(part),
                        share,
                    },
                );
            }
            Child::Group(id, label, parts) => {
                let prim = unique(&mut used, identifier(label, "Group"));
                let _ = writeln!(out, "    def Xform \"{prim}\" (");
                let _ = writeln!(out, "        customData = {{");
                let _ = writeln!(out, "            string name = {}", quoted(label));
                let _ = writeln!(out, "            string group = {}", quoted(id));
                let _ = writeln!(out, "        }}");
                let _ = writeln!(out, "    )");
                let _ = writeln!(out, "    {{");
                let mut inside: HashSet<String> = HashSet::new();
                for (i, part) in parts.iter().enumerate() {
                    if i > 0 {
                        out.push('\n');
                    }
                    let prim = unique(&mut inside, identifier(&part.name, "Part"));
                    write_part(
                        &mut out,
                        "        ",
                        &prim,
                        scene,
                        part,
                        PartMesh {
                            material: &material_paths[part.material],
                            prototype: prototype(part),
                            share,
                        },
                    );
                }
                let _ = writeln!(out, "    }}");
            }
        }
    }
    out.push_str("}\n");
    out
}

/// The zip path of cutout mask `c`.
pub fn cutout_file(c: usize) -> String {
    format!("textures/c{}.png", c + 1)
}

fn write_cutout_shaders(out: &mut String, path: &str, c: usize) {
    let pad = "            ";
    let _ = writeln!(out);
    let _ = writeln!(out, "{pad}def Shader \"CutoutSt\"");
    let _ = writeln!(out, "{pad}{{");
    let _ = writeln!(
        out,
        "{pad}    uniform token info:id = \"UsdPrimvarReader_float2\""
    );
    let _ = writeln!(out, "{pad}    string inputs:varname = \"st\"");
    let _ = writeln!(out, "{pad}    float2 outputs:result");
    let _ = writeln!(out, "{pad}}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "{pad}def Shader \"Cutout\"");
    let _ = writeln!(out, "{pad}{{");
    let _ = writeln!(out, "{pad}    uniform token info:id = \"UsdUVTexture\"");
    let _ = writeln!(out, "{pad}    asset inputs:file = @{}@", cutout_file(c));
    let _ = writeln!(
        out,
        "{pad}    float2 inputs:st.connect = <{path}/CutoutSt.outputs:result>"
    );
    let _ = writeln!(out, "{pad}    token inputs:wrapS = \"clamp\"");
    let _ = writeln!(out, "{pad}    token inputs:wrapT = \"clamp\"");
    let _ = writeln!(out, "{pad}    token inputs:sourceColorSpace = \"raw\"");
    let _ = writeln!(out, "{pad}    float outputs:a");
    let _ = writeln!(out, "{pad}}}");
}

/// The zip path of occlusion map `o`.
pub fn occlusion_file(o: usize, image: &SceneImage) -> String {
    let ext = if image.mime == "image/png" {
        "png"
    } else {
        "jpg"
    };
    format!("textures/o{}.{ext}", o + 1)
}

/// The occlusion map read on `st1`; the varname is written out, not
/// connected, which older Quick Look versions need for a second uv set.
fn write_occlusion_shaders(out: &mut String, path: &str, file: &str) {
    let pad = "            ";
    let _ = writeln!(out);
    let _ = writeln!(out, "{pad}def Shader \"OcclusionSt\"");
    let _ = writeln!(out, "{pad}{{");
    let _ = writeln!(
        out,
        "{pad}    uniform token info:id = \"UsdPrimvarReader_float2\""
    );
    let _ = writeln!(out, "{pad}    string inputs:varname = \"st1\"");
    let _ = writeln!(out, "{pad}    float2 outputs:result");
    let _ = writeln!(out, "{pad}}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "{pad}def Shader \"Occlusion\"");
    let _ = writeln!(out, "{pad}{{");
    let _ = writeln!(out, "{pad}    uniform token info:id = \"UsdUVTexture\"");
    let _ = writeln!(out, "{pad}    asset inputs:file = @{file}@");
    let _ = writeln!(
        out,
        "{pad}    float2 inputs:st.connect = <{path}/OcclusionSt.outputs:result>"
    );
    let _ = writeln!(out, "{pad}    token inputs:wrapS = \"clamp\"");
    let _ = writeln!(out, "{pad}    token inputs:wrapT = \"clamp\"");
    let _ = writeln!(out, "{pad}    token inputs:sourceColorSpace = \"raw\"");
    let _ = writeln!(out, "{pad}    float outputs:r");
    let _ = writeln!(out, "{pad}}}");
}

/// The zip path of one image of texture set `t`.
pub fn texture_file(t: usize, kind: &str, set: &SceneTexture) -> Option<String> {
    let image = match kind {
        "color" => set.base_color.as_ref(),
        "normal" => set.normal.as_ref(),
        _ => set.roughness.as_ref(),
    }?;
    Some(format!("textures/t{}_{kind}.{}", t + 1, image.extension()))
}

fn write_texture_shaders(
    out: &mut String,
    path: &str,
    t: usize,
    set: &SceneTexture,
    m: &super::SceneMaterial,
) {
    let pad = "            ";
    let _ = writeln!(out);
    let _ = writeln!(out, "{pad}def Shader \"St\"");
    let _ = writeln!(out, "{pad}{{");
    let _ = writeln!(
        out,
        "{pad}    uniform token info:id = \"UsdPrimvarReader_float2\""
    );
    let _ = writeln!(out, "{pad}    string inputs:varname = \"st\"");
    let _ = writeln!(out, "{pad}    float2 outputs:result");
    let _ = writeln!(out, "{pad}}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "{pad}def Shader \"Tiling\"");
    let _ = writeln!(out, "{pad}{{");
    let _ = writeln!(out, "{pad}    uniform token info:id = \"UsdTransform2d\"");
    let _ = writeln!(
        out,
        "{pad}    float2 inputs:in.connect = <{path}/St.outputs:result>"
    );
    let _ = writeln!(
        out,
        "{pad}    float inputs:rotation = {}",
        number(
            if set.uv_mapped {
                0.0
            } else {
                -set.rotation_deg
            },
            6
        )
    );
    let repeat = if set.uv_mapped { 1.0 } else { set.repeat };
    let _ = writeln!(
        out,
        "{pad}    float2 inputs:scale = ({}, {})",
        number(repeat, 6),
        number(repeat, 6)
    );
    let _ = writeln!(out, "{pad}    float2 outputs:result");
    let _ = writeln!(out, "{pad}}}");
    let s = set.normal_scale;
    let kinds: [(&str, &str, &str, String, String, &str); 3] = [
        (
            "color",
            "Color",
            "sRGB",
            format!(
                "({}, {}, {}, 1)",
                number(m.rgb[0], 6),
                number(m.rgb[1], 6),
                number(m.rgb[2], 6)
            ),
            "(0, 0, 0, 0)".into(),
            "float3 outputs:rgb",
        ),
        (
            "normal",
            "Normal",
            "raw",
            format!("({}, {}, 2, 1)", number(2.0 * s, 6), number(2.0 * s, 6)),
            format!("({}, {}, -1, 0)", number(-s, 6), number(-s, 6)),
            "float3 outputs:rgb",
        ),
        (
            "roughness",
            "Roughness",
            "raw",
            format!("(1, {}, 1, 1)", number(m.roughness, 6)),
            "(0, 0, 0, 0)".into(),
            "float outputs:g",
        ),
    ];
    for (kind, prim, space, scale, bias, output) in kinds {
        let Some(file) = texture_file(t, kind, set) else {
            continue;
        };
        let _ = writeln!(out);
        let _ = writeln!(out, "{pad}def Shader \"{prim}\"");
        let _ = writeln!(out, "{pad}{{");
        let _ = writeln!(out, "{pad}    uniform token info:id = \"UsdUVTexture\"");
        let _ = writeln!(out, "{pad}    asset inputs:file = @{file}@");
        let _ = writeln!(
            out,
            "{pad}    float2 inputs:st.connect = <{path}/Tiling.outputs:result>"
        );
        let _ = writeln!(out, "{pad}    token inputs:wrapS = \"repeat\"");
        let _ = writeln!(out, "{pad}    token inputs:wrapT = \"repeat\"");
        let _ = writeln!(out, "{pad}    token inputs:sourceColorSpace = \"{space}\"");
        let _ = writeln!(out, "{pad}    float4 inputs:scale = {scale}");
        let _ = writeln!(out, "{pad}    float4 inputs:bias = {bias}");
        let _ = writeln!(out, "{pad}    {output}");
        if kind == "color" && set.alpha_cutoff.is_some() {
            let _ = writeln!(out, "{pad}    float outputs:a");
        }
        let _ = writeln!(out, "{pad}}}");
    }
}

pub(crate) fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, slot) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 == 1 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
        *slot = c;
    }
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc = table[((crc ^ u32::from(b)) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

/// 1 January 1980, midnight: the zip's first day.
const DOS_TIME: u16 = 0;
const DOS_DATE: u16 = 0x0021;

/// A zip of stored files whose data each start on a multiple of 64 bytes.
pub fn stored_zip(files: &[(&str, &[u8])]) -> Result<Vec<u8>, String> {
    let too_big = || "model is over 4 GB".to_string();
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    for (name, data) in files {
        let size = u32::try_from(data.len()).map_err(|_| too_big())?;
        let offset = u32::try_from(out.len()).map_err(|_| too_big())?;
        let crc = crc32(data);
        // The padding is an extra field of its own: 4 bytes of header, then
        // zeros.
        let head = out.len() + 30 + name.len();
        let mut extra = (64 - head % 64) % 64;
        if extra > 0 && extra < 4 {
            extra += 64;
        }
        let common = |v: &mut Vec<u8>| {
            v.extend_from_slice(&10u16.to_le_bytes());
            v.extend_from_slice(&0u16.to_le_bytes());
            v.extend_from_slice(&0u16.to_le_bytes());
            v.extend_from_slice(&DOS_TIME.to_le_bytes());
            v.extend_from_slice(&DOS_DATE.to_le_bytes());
            v.extend_from_slice(&crc.to_le_bytes());
            v.extend_from_slice(&size.to_le_bytes());
            v.extend_from_slice(&size.to_le_bytes());
            v.extend_from_slice(&(name.len() as u16).to_le_bytes());
        };
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        common(&mut out);
        out.extend_from_slice(&(extra as u16).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        if extra > 0 {
            out.extend_from_slice(&0x1986u16.to_le_bytes());
            out.extend_from_slice(&((extra - 4) as u16).to_le_bytes());
            out.resize(out.len() + extra - 4, 0);
        }
        out.extend_from_slice(data);

        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&10u16.to_le_bytes());
        common(&mut central);
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let at = u32::try_from(out.len()).map_err(|_| too_big())?;
    let size = u32::try_from(central.len()).map_err(|_| too_big())?;
    u32::try_from(out.len() + central.len() + 22).map_err(|_| too_big())?;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&at.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    Ok(out)
}

pub fn write_usdz(
    scene: &Scene,
    name: &str,
    anchoring: Option<Anchoring>,
    share: bool,
) -> Result<Vec<u8>, String> {
    let layer = write_usda(scene, name, anchoring, share);
    let mut names: Vec<String> = Vec::new();
    let mut datas: Vec<&[u8]> = Vec::new();
    for (t, set) in scene.textures.iter().enumerate() {
        if !scene.materials.iter().any(|m| m.texture == Some(t)) {
            continue;
        }
        for (kind, image) in [
            ("color", &set.base_color),
            ("normal", &set.normal),
            ("roughness", &set.roughness),
        ] {
            if let (Some(file), Some(image)) = (texture_file(t, kind, set), image) {
                names.push(file);
                datas.push(&image.data);
            }
        }
    }
    for (c, image) in scene.cutouts.iter().enumerate() {
        if scene.materials.iter().any(|m| m.cutout == Some(c)) {
            names.push(cutout_file(c));
            datas.push(&image.data);
        }
    }
    for (o, image) in scene.occlusions.iter().enumerate() {
        if scene.materials.iter().any(|m| m.occlusion == Some(o)) {
            names.push(occlusion_file(o, image));
            datas.push(&image.data);
        }
    }
    let mut files: Vec<(&str, &[u8])> = vec![(LAYER, layer.as_bytes())];
    for (name, data) in names.iter().zip(datas) {
        files.push((name.as_str(), data));
    }
    stored_zip(&files)
}
