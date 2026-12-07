use serde_json::{json, Value};

use super::write_mesh_json;

fn fixture(name: &str) -> Value {
    let text = std::fs::read_to_string(format!("{}/fixtures/{name}", env!("CARGO_MANIFEST_DIR")))
        .expect("fixture");
    serde_json::from_str(&text).expect("json")
}

/// A cube of 20 mm twice: once in place, once 100 mm along x, the second
/// mirrored, plus a part on an exact solid.
fn three_cubes() -> Value {
    let mut v = fixture("mesh_cube.view.json");
    v["parts"] = json!([
        { "id": "a", "solid": "cube", "material": "RVS 304", "color": "#c0c0c8",
          "metalness": 1.0, "roughness": 0.4, "group": "frame",
          "groupName": { "nl": "Frame", "en": "Frame" },
          "name": { "nl": "Kubus links", "en": "Left cube" } },
        { "id": "b", "solid": "cube", "material": "RVS 304", "color": "#c0c0c8",
          "metalness": 1.0, "roughness": 0.4, "position": [100, 0, 0], "group": "frame" },
        { "id": "c", "solid": "cube", "material": "Staal", "color": "#202020", "group": "alone",
          "position": [0, 100, 0], "matrix": [[-1, 0, 0], [0, 1, 0], [0, 0, 1]] },
    ]);
    v
}

fn run(view: &Value, format: &str) -> super::MeshOut {
    let options = json!({ "format": format, "name": "cubes", "lang": "nl" });
    write_mesh_json(&view.to_string(), &options.to_string()).expect("written")
}

fn glb_json(data: &[u8]) -> (Value, usize) {
    assert_eq!(&data[0..4], b"glTF");
    assert_eq!(u32::from_le_bytes(data[4..8].try_into().unwrap()), 2);
    assert_eq!(
        u32::from_le_bytes(data[8..12].try_into().unwrap()) as usize,
        data.len()
    );
    let len = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
    assert_eq!(&data[16..20], b"JSON");
    assert_eq!(len % 4, 0);
    let doc: Value = serde_json::from_slice(&data[20..20 + len]).unwrap();
    let bin_at = 20 + len;
    let bin_len = u32::from_le_bytes(data[bin_at..bin_at + 4].try_into().unwrap()) as usize;
    assert_eq!(&data[bin_at + 4..bin_at + 8], b"BIN\0");
    assert_eq!(bin_at + 8 + bin_len, data.len());
    assert_eq!(
        doc["buffers"][0]["byteLength"].as_u64().unwrap() as usize,
        bin_len
    );
    (doc, bin_len)
}

#[test]
fn glb_is_a_valid_container_with_a_metre_y_up_root() {
    let out = run(&three_cubes(), "glb");
    assert_eq!(out.files.len(), 1);
    assert_eq!(out.files[0].name, "cubes.glb");
    let (doc, _) = glb_json(&out.files[0].data);
    assert_eq!(doc["asset"]["version"], "2.0");
    let root = &doc["nodes"][0];
    assert_eq!(root["name"], "cubes");
    let m: Vec<f64> = serde_json::from_value(root["matrix"].clone()).unwrap();
    // Column 1 (y) goes to −z, column 2 (z) goes to +y.
    assert_eq!(m[6], -0.001);
    assert_eq!(m[9], 0.001);
}

#[test]
fn glb_groups_names_and_gives_every_part_its_own_mesh() {
    let out = run(&three_cubes(), "glb");
    let (doc, _) = glb_json(&out.files[0].data);
    let nodes = doc["nodes"].as_array().unwrap();
    let named = |n: &str| nodes.iter().find(|x| x["name"] == n).unwrap();
    let frame = named("Frame");
    assert_eq!(frame["children"].as_array().unwrap().len(), 2);
    let left = named("Kubus links");
    assert_eq!(left["extras"]["partId"], "a");
    assert_eq!(left["extras"]["material"], "RVS 304");
    assert!(left.get("matrix").is_none(), "identity is left out");
    let b = nodes.iter().find(|x| x["extras"]["partId"] == "b").unwrap();
    assert_ne!(
        b["mesh"], left["mesh"],
        "equal parts keep their own mesh, to animate each one"
    );
    let c = nodes.iter().find(|x| x["extras"]["partId"] == "c").unwrap();
    assert!(
        c["extras"].get("thickness").is_none(),
        "unknown thickness is left out"
    );
    // Parts a and b share a group; c is alone in its own, so it has no node.
    assert_eq!(nodes.len(), 5, "root, group, three parts");
    assert_ne!(c["mesh"], left["mesh"], "mirrored: baked");
    // Two looks; three parts, three meshes, each with its own positions and
    // indices (no normals).
    assert_eq!(doc["materials"].as_array().unwrap().len(), 2);
    assert_eq!(doc["meshes"].as_array().unwrap().len(), 3);
    assert_eq!(doc["accessors"].as_array().unwrap().len(), 6);
    let positions: Vec<&Value> = doc["meshes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| &m["primitives"][0]["attributes"]["POSITION"])
        .collect();
    assert_ne!(positions[0], positions[1], "no shared buffers either");
    let pbr = &doc["materials"][0]["pbrMetallicRoughness"];
    assert_eq!(pbr["metallicFactor"], 1.0);
    assert_eq!(pbr["roughnessFactor"], 0.4);
}

#[test]
fn glb_mirrored_mesh_stays_outward() {
    let out = run(&three_cubes(), "glb");
    let data = &out.files[0].data;
    let (doc, _) = glb_json(data);
    // The baked cube: its first triangle's normal must point away from its
    // centre, as the original's does.
    let bin_at = 20 + u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize + 8;
    let read = |accessor: usize| -> Vec<u8> {
        let a = &doc["accessors"][accessor];
        let v = &doc["bufferViews"][a["bufferView"].as_u64().unwrap() as usize];
        let off = bin_at + v["byteOffset"].as_u64().unwrap() as usize;
        data[off..off + v["byteLength"].as_u64().unwrap() as usize].to_vec()
    };
    for mesh in doc["meshes"].as_array().unwrap() {
        let prim = &mesh["primitives"][0];
        let pos = read(prim["attributes"]["POSITION"].as_u64().unwrap() as usize);
        let idx = read(prim["indices"].as_u64().unwrap() as usize);
        let p = |i: usize| -> [f64; 3] {
            [0, 1, 2].map(|k| {
                let o = i * 12 + k * 4;
                f64::from(f32::from_le_bytes(pos[o..o + 4].try_into().unwrap()))
            })
        };
        let n = pos.len() / 12;
        let c = (0..n).fold([0.0; 3], |s, i| {
            [0, 1, 2].map(|k| s[k] + p(i)[k] / n as f64)
        });
        let mut outward = 0;
        assert_eq!(
            doc["accessors"][prim["indices"].as_u64().unwrap() as usize]["componentType"],
            5123
        );
        for t in idx.chunks(6) {
            let [a, b, cc] = [0, 1, 2]
                .map(|k| p(u16::from_le_bytes(t[k * 2..k * 2 + 2].try_into().unwrap()) as usize));
            let nrm = super::facet_normal(&[a, b, cc]);
            let to = [0, 1, 2].map(|k| a[k] - c[k]);
            if nrm[0] * to[0] + nrm[1] * to[1] + nrm[2] * to[2] > 0.0 {
                outward += 1;
            }
        }
        assert_eq!(outward, idx.len() / 6, "{}", mesh["name"]);
    }
}

#[test]
fn stl_merges_every_part_in_millimetres() {
    let out = run(&three_cubes(), "stl");
    let data = &out.files[0].data;
    assert!(!data.starts_with(b"solid"));
    let n = u32::from_le_bytes(data[80..84].try_into().unwrap()) as usize;
    assert_eq!(n, 36);
    assert_eq!(data.len(), 84 + 50 * n);
    let mut max_x = f32::MIN;
    let mut min_x = f32::MAX;
    for t in 0..n {
        for v in 1..4 {
            let o = 84 + t * 50 + v * 12;
            let x = f32::from_le_bytes(data[o..o + 4].try_into().unwrap());
            max_x = max_x.max(x);
            min_x = min_x.min(x);
        }
    }
    assert_eq!(max_x, 120.0);
    assert_eq!(min_x, -20.0, "the mirrored cube");
}

#[test]
fn obj_has_an_object_per_part_y_up_and_its_mtl() {
    let out = run(&three_cubes(), "obj");
    assert_eq!(out.files.len(), 2);
    let obj = String::from_utf8(out.files[0].data.clone()).unwrap();
    let mtl = String::from_utf8(out.files[1].data.clone()).unwrap();
    assert!(obj.contains("mtllib cubes.mtl"));
    assert_eq!(obj.lines().filter(|l| l.starts_with("o ")).count(), 3);
    assert!(obj.contains("o Kubus links"));
    assert_eq!(obj.lines().filter(|l| l.starts_with("v ")).count(), 72);
    assert_eq!(obj.lines().filter(|l| l.starts_with("f ")).count(), 36);
    // The cube 100 mm along y sits 100 mm along −z once Y is up.
    assert!(obj
        .lines()
        .any(|l| l.starts_with("v ") && l.ends_with(" -120")));
    assert!(mtl.contains("newmtl m1_RVS_304"));
    assert!(mtl.contains("newmtl m2_Staal"));
    assert!(mtl.contains("Pm 1"));
    for l in obj.lines().filter(|l| l.starts_with("f ")) {
        for i in l.split_whitespace().skip(1) {
            let i: usize = i.parse().unwrap();
            assert!((1..=72).contains(&i));
        }
    }
}

#[test]
fn normals_are_written_when_the_mesh_has_them() {
    let mut v = three_cubes();
    let count = v["solids"][0]["mesh"]["vertices"].as_array().unwrap().len();
    v["solids"][0]["mesh"]["normals"] = json!(vec![[0.0, 0.0, 1.0]; count]);
    let (doc, _) = glb_json(&run(&v, "glb").files[0].data);
    assert!(doc["meshes"][0]["primitives"][0]["attributes"]["NORMAL"].is_u64());
    let obj = String::from_utf8(run(&v, "obj").files[0].data.clone()).unwrap();
    assert!(obj.contains("vn 0 1 0"), "z up becomes y up");
    assert!(obj.lines().any(|l| l.starts_with("f ") && l.contains("//")));
}

#[test]
fn exact_solids_are_skipped_with_a_reason() {
    let mut v = three_cubes();
    let exact = fixture("short_flange.view.json");
    v["solids"]
        .as_array_mut()
        .unwrap()
        .push(exact["solids"][0].clone());
    let id = exact["solids"][0]["id"].clone();
    v["parts"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "id": "flange", "solid": id }));
    let out = run(&v, "glb");
    assert!(out.skipped.iter().any(|(i, _)| i == "flange"));
    assert!(out
        .skipped
        .iter()
        .any(|(i, m)| *i == id && m.contains("no triangles")));
}

#[test]
fn nothing_to_write_or_bad_input_is_an_error() {
    let exact = fixture("short_flange.view.json");
    let opts = json!({ "format": "stl", "name": "x" }).to_string();
    assert!(write_mesh_json(&exact.to_string(), &opts).is_err());
    let mut v = three_cubes();
    v["parts"][0]["color"] = json!("red");
    assert!(write_mesh_json(&v.to_string(), &opts).is_err());
    let bad = json!({ "format": "fbx", "name": "x" }).to_string();
    assert!(write_mesh_json(&three_cubes().to_string(), &bad).is_err());
    let path = json!({ "format": "glb", "name": "../x" }).to_string();
    assert!(write_mesh_json(&three_cubes().to_string(), &path).is_err());
    let mut v = three_cubes();
    v["parts"][0]["roughness"] = json!(2.0);
    assert!(write_mesh_json(&v.to_string(), &opts).is_err());
}

#[test]
fn json_result_carries_base64_files() {
    let out = run(&fixture("mesh_washers.view.json"), "glb");
    let v = out.to_json();
    assert_eq!(v["ok"], true);
    assert_eq!(v["files"][0]["mime"], "model/gltf-binary");
    assert!(v["files"][0]["data"]
        .as_str()
        .unwrap()
        .starts_with("Z2xURg"));
}

/// The one file of a stored zip: its name and its bytes.
fn usdz_layer(data: &[u8]) -> (String, String) {
    assert_eq!(&data[0..4], b"PK\x03\x04");
    assert_eq!(u16::from_le_bytes(data[8..10].try_into().unwrap()), 0);
    let size = u32::from_le_bytes(data[18..22].try_into().unwrap()) as usize;
    let name_len = u16::from_le_bytes(data[26..28].try_into().unwrap()) as usize;
    let extra_len = u16::from_le_bytes(data[28..30].try_into().unwrap()) as usize;
    let start = 30 + name_len + extra_len;
    assert_eq!(start % 64, 0);
    let name = String::from_utf8(data[30..30 + name_len].to_vec()).unwrap();
    let text = String::from_utf8(data[start..start + size].to_vec()).unwrap();
    assert_eq!(&data[start + size..start + size + 4], b"PK\x01\x02");
    assert_eq!(&data[data.len() - 22..data.len() - 18], b"PK\x05\x06");
    (name, text)
}

#[test]
fn usdz_is_a_stored_zip_with_a_metre_y_up_scene() {
    let out = run(&three_cubes(), "usdz");
    assert_eq!(out.files.len(), 1);
    assert_eq!(out.files[0].name, "cubes.usdz");
    assert_eq!(out.files[0].mime, "model/vnd.usdz+zip");
    let (name, text) = usdz_layer(&out.files[0].data);
    assert_eq!(name, "model.usda");
    assert!(text.starts_with("#usda 1.0\n"));
    assert!(text.contains("defaultPrim = \"cubes\""));
    assert!(text.contains("metersPerUnit = 1\n"));
    assert!(text.contains("upAxis = \"Y\""));
    assert!(text.contains(
        "matrix4d xformOp:transform = ( (0.001, 0, 0, 0), (0, 0, -0.001, 0), (0, 0.001, 0, 0), (0, 0, 0, 1) )"
    ));
    // CRC-32 of the layer, as every zip reader checks it.
    let crc = u32::from_le_bytes(out.files[0].data[14..18].try_into().unwrap());
    let mut want = 0xFFFF_FFFFu32;
    for b in text.bytes() {
        want ^= u32::from(b);
        for _ in 0..8 {
            want = if want & 1 == 1 {
                0xEDB8_8320 ^ (want >> 1)
            } else {
                want >> 1
            };
        }
    }
    assert_eq!(crc, !want);
}

#[test]
fn usdz_keeps_the_tree_and_gives_every_part_its_own_mesh() {
    let out = run(&three_cubes(), "usdz");
    let (_, text) = usdz_layer(&out.files[0].data);
    // The group of two is a transform with its two parts; the group of one
    // is the part itself.
    let frame = text.find("def Xform \"Frame\"").expect("group");
    let left = text.find("def Xform \"Kubus_links\"").expect("named part");
    let b = text.find("def Xform \"b\"").expect("part b");
    let c = text.find("def Xform \"c\"").expect("part c");
    assert!(frame < left && left < b && b < c);
    assert!(text.contains("string name = \"Kubus links\""));
    assert!(text.contains("string group = \"frame\""));
    assert!(!text.contains("def Xform \"alone\""));
    assert!(text.contains("string material = \"RVS 304\""));
    // Equal parts do not share: three parts, three meshes, nothing
    // instanced or referenced.
    assert_eq!(text.matches("def Mesh \"Geometry\"").count(), 3);
    assert!(!text.contains("instanceable"));
    assert!(!text.contains("references"));
    // Two looks, each bound.
    assert_eq!(text.matches("def Material ").count(), 2);
    assert_eq!(
        text.matches("rel material:binding = </cubes/Materials/m1>")
            .count(),
        2
    );
    assert_eq!(
        text.matches("rel material:binding = </cubes/Materials/m2>")
            .count(),
        1
    );
    assert!(text.contains("float inputs:roughness = 0.4\n"));
    // Part b stands 100 mm along x.
    assert!(text.contains("(100, 0, 0, 1) )"));
}

#[test]
fn usdz_mirrored_mesh_is_baked_and_names_stay_unique() {
    let mut v = three_cubes();
    v["parts"][1]["name"] = json!({ "nl": "Kubus-links" });
    v["parts"][2]["name"] = json!({ "nl": "1 é" });
    let out = run(&v, "usdz");
    let (_, text) = usdz_layer(&out.files[0].data);
    assert!(text.contains("def Xform \"Kubus_links\""));
    assert!(text.contains("def Xform \"Kubus_links_2\""));
    assert!(text.contains("def Xform \"_1\""));
    assert!(text.contains("string name = \"1 é\""));
    // The mirrored cube has no mirror in its transform: only its place.
    assert!(text.contains("( (1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 100, 0, 1) )"));
    assert!(!text.contains("(-1, 0, 0, 0)"));
    // Equal input, equal bytes.
    assert_eq!(out.files[0].data, run(&v, "usdz").files[0].data);
}

#[test]
fn opacity_is_written_in_glb_usdz_and_obj() {
    let mut v = three_cubes();
    v["parts"][2]["opacity"] = json!(0.3);
    let (doc, _) = glb_json(&run(&v, "glb").files[0].data);
    let glass: Vec<&Value> = doc["materials"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["alphaMode"] == "BLEND")
        .collect();
    assert_eq!(glass.len(), 1);
    assert_eq!(glass[0]["pbrMetallicRoughness"]["baseColorFactor"][3], 0.3);
    let opaque = doc["materials"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m.get("alphaMode").is_none())
        .unwrap();
    assert_eq!(opaque["pbrMetallicRoughness"]["baseColorFactor"][3], 1.0);

    let (_, text) = usdz_layer(&run(&v, "usdz").files[0].data);
    assert_eq!(text.matches("float inputs:opacity = 0.3\n").count(), 1);

    let obj = run(&v, "obj");
    let mtl = String::from_utf8(obj.files[1].data.clone()).unwrap();
    assert_eq!(mtl.matches("\nd 0.3\n").count(), 1);
    assert_eq!(mtl.matches("\nd 1\n").count(), 1);

    // The same look with another opacity is another material.
    v["parts"][1]["opacity"] = json!(0.5);
    let (doc, _) = glb_json(&run(&v, "glb").files[0].data);
    assert_eq!(doc["materials"].as_array().unwrap().len(), 3);

    v["parts"][1]["opacity"] = json!(1.5);
    let options = json!({ "format": "glb", "name": "cubes" });
    let e = write_mesh_json(&v.to_string(), &options.to_string()).unwrap_err();
    assert!(e.contains("opacity"), "{e}");
}

#[test]
fn usdz_anchoring_says_floor_or_wall_and_is_left_out_without_it() {
    let view = three_cubes().to_string();
    let layer = |anchoring: Option<&str>| {
        let mut options = json!({ "format": "usdz", "name": "cubes" });
        if let Some(a) = anchoring {
            options["anchoring"] = json!(a);
        }
        let out = write_mesh_json(&view, &options.to_string()).expect("written");
        usdz_layer(&out.files[0].data).1
    };
    let none = layer(None);
    assert!(!none.contains("preliminary:"));
    assert!(!none.contains("Preliminary_AnchoringAPI"));
    let floor = layer(Some("floor"));
    assert!(floor.contains("prepend apiSchemas = [\"Preliminary_AnchoringAPI\"]"));
    assert!(floor.contains("uniform token preliminary:anchoring:type = \"plane\""));
    assert!(floor.contains("uniform token preliminary:planeAnchoring:alignment = \"horizontal\""));
    let wall = layer(Some("wall"));
    assert!(wall.contains("uniform token preliminary:planeAnchoring:alignment = \"vertical\""));
    // The anchor does not move the model.
    assert_eq!(floor.replace("horizontal", "vertical"), wall);
    let bad = json!({ "format": "usdz", "name": "cubes", "anchoring": "ceiling" });
    assert!(write_mesh_json(&view, &bad.to_string()).is_err());
    // Other formats take the option and ignore it.
    let glb = json!({ "format": "glb", "name": "cubes", "anchoring": "wall" });
    assert!(write_mesh_json(&view, &glb.to_string()).is_ok());
}

fn run_shared(view: &Value, format: &str) -> super::MeshOut {
    let options = json!({ "format": format, "name": "cubes", "lang": "nl", "share": true });
    write_mesh_json(&view.to_string(), &options.to_string()).expect("written")
}

#[test]
fn glb_share_points_equal_parts_at_one_mesh() {
    let (apart, _) = glb_json(&run(&three_cubes(), "glb").files[0].data);
    let (shared, _) = glb_json(&run_shared(&three_cubes(), "glb").files[0].data);
    assert_eq!(apart["meshes"].as_array().unwrap().len(), 3);
    // a and b: same solid, same look, moved only. c is mirrored and keeps a baked mesh.
    assert_eq!(shared["meshes"].as_array().unwrap().len(), 2);
    let nodes = shared["nodes"].as_array().unwrap();
    let mesh_of = |name: &str| {
        nodes
            .iter()
            .find(|n| n["extras"]["partId"] == name)
            .unwrap()["mesh"]
            .clone()
    };
    assert_eq!(mesh_of("a"), mesh_of("b"));
    assert_ne!(mesh_of("a"), mesh_of("c"));
    assert_eq!(nodes.len(), apart["nodes"].as_array().unwrap().len());
}

#[test]
fn usdz_share_writes_a_prototype_once_and_references_it() {
    let (_, apart) = usdz_layer(&run(&three_cubes(), "usdz").files[0].data);
    let (_, shared) = usdz_layer(&run_shared(&three_cubes(), "usdz").files[0].data);
    assert!(!apart.contains("Prototypes"));
    assert!(shared.contains("    class Scope \"Prototypes\""));
    assert_eq!(shared.matches("def Mesh \"Shape_0\"").count(), 1);
    assert_eq!(
        shared
            .matches("prepend references = </cubes/Prototypes/Shape_0>")
            .count(),
        2
    );
    assert_eq!(shared.matches("point3f[] points").count(), 2);
    assert_eq!(apart.matches("point3f[] points").count(), 3);
}

#[test]
fn share_keeps_a_scaled_mesh_whole_and_shared() {
    // A maquette: every part scaled down by the same factor.
    let mut v = three_cubes();
    for part in v["parts"].as_array_mut().unwrap().iter_mut().take(2) {
        part["matrix"] = json!([[0.1, 0, 0], [0, 0.1, 0], [0, 0, 0.1]]);
    }
    let (apart, _) = glb_json(&run(&v, "glb").files[0].data);
    let (shared, _) = glb_json(&run_shared(&v, "glb").files[0].data);
    assert_eq!(apart["meshes"].as_array().unwrap().len(), 3);
    assert_eq!(shared["meshes"].as_array().unwrap().len(), 2);
    let scaled = shared["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["extras"]["partId"] == "a")
        .unwrap()["matrix"]
        .clone();
    assert!((scaled[0].as_f64().unwrap() - 0.1).abs() < 1e-12);
    let (_, layer) = usdz_layer(&run_shared(&v, "usdz").files[0].data);
    assert_eq!(layer.matches("prepend references").count(), 2);
}

#[test]
fn glb_quantized_points_come_back_within_a_step() {
    let view = three_cubes();
    let options = json!({ "format": "glb", "name": "cubes", "lang": "nl", "quantize": true });
    let out = write_mesh_json(&view.to_string(), &options.to_string()).expect("written");
    let plain = run(&view, "glb");
    let data = &out.files[0].data;
    let (doc, _) = glb_json(data);
    let (plain_head, _) = glb_json(&plain.files[0].data);
    assert!(
        doc["buffers"][0]["byteLength"].as_u64() < plain_head["buffers"][0]["byteLength"].as_u64()
    );
    assert_eq!(doc["extensionsRequired"], json!(["KHR_mesh_quantization"]));
    let (plain_doc, _) = glb_json(&plain.files[0].data);
    let bin = |data: &[u8], doc: &Value, accessor: usize| -> Vec<u8> {
        let bin_at = 20 + u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize + 8;
        let a = &doc["accessors"][accessor];
        let v = &doc["bufferViews"][a["bufferView"].as_u64().unwrap() as usize];
        let off = bin_at + v["byteOffset"].as_u64().unwrap() as usize;
        data[off..off + v["byteLength"].as_u64().unwrap() as usize].to_vec()
    };
    let nodes = doc["nodes"].as_array().unwrap();
    let mut checked = 0;
    for (m, mesh) in doc["meshes"].as_array().unwrap().iter().enumerate() {
        let holder = nodes.iter().find(|n| n["mesh"] == json!(m)).unwrap();
        let scale = holder["scale"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_f64().unwrap())
            .collect::<Vec<_>>();
        let shift = holder["translation"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_f64().unwrap())
            .collect::<Vec<_>>();
        assert!((scale[0] - scale[1]).abs() < 1e-12 && (scale[1] - scale[2]).abs() < 1e-12);
        let prim = &mesh["primitives"][0];
        let accessor = prim["attributes"]["POSITION"].as_u64().unwrap() as usize;
        assert_eq!(doc["accessors"][accessor]["componentType"], 5122);
        let q = bin(data, &doc, accessor);
        let plain_prim = &plain_doc["meshes"][m]["primitives"][0];
        let f = bin(
            &plain.files[0].data,
            &plain_doc,
            plain_prim["attributes"]["POSITION"].as_u64().unwrap() as usize,
        );
        for i in 0..f.len() / 12 {
            for k in 0..3 {
                let want = f64::from(f32::from_le_bytes(
                    f[i * 12 + k * 4..i * 12 + k * 4 + 4].try_into().unwrap(),
                ));
                let got = f64::from(i16::from_le_bytes(
                    q[i * 8 + k * 2..i * 8 + k * 2 + 2].try_into().unwrap(),
                )) * scale[k]
                    + shift[k];
                assert!((want - got).abs() <= scale[k], "{want} vs {got}");
                checked += 1;
            }
        }
        if let Some(normal) = prim["attributes"]["NORMAL"].as_u64() {
            assert_eq!(doc["accessors"][normal as usize]["componentType"], 5120);
            assert_eq!(doc["accessors"][normal as usize]["normalized"], true);
        }
    }
    assert!(checked > 0);
}
