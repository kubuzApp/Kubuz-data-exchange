use serde_json::{json, Value};

use super::{box_uvs, unbase64, write_mesh_json, SceneMesh};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n0000";
const JPG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3];

fn b64(bytes: &[u8]) -> String {
    crate::drawing::base64(bytes)
}

fn textured() -> Value {
    let text = std::fs::read_to_string(format!(
        "{}/fixtures/mesh_cube.view.json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let mut v: Value = serde_json::from_str(&text).unwrap();
    v["textures"] = json!([{
        "id": "oak", "repeat": 2.0, "rotationDeg": 90.0, "normalScale": 0.5,
        "baseColor": { "mime": "image/jpeg", "data": b64(JPG) },
        "normal": { "mime": "image/png", "data": b64(PNG) },
        "roughness": { "mime": "image/jpeg", "data": b64(JPG) },
    }, {
        "id": "unused", "baseColor": { "mime": "image/png", "data": b64(PNG) },
    }]);
    v["parts"] = json!([
        { "id": "a", "solid": "cube", "material": "Eik", "color": "#c08040", "roughness": 0.6,
          "metalness": 0.0, "texture": "oak" },
        { "id": "b", "solid": "cube", "material": "Staal", "color": "#202020", "position": [100, 0, 0] },
    ]);
    v
}

fn run(view: &Value, format: &str) -> Result<super::MeshOut, String> {
    let options = json!({ "format": format, "name": "cubes" });
    write_mesh_json(&view.to_string(), &options.to_string())
}

#[test]
fn base64_round_trips() {
    let bytes: Vec<u8> = (0..=255).collect();
    assert_eq!(unbase64(&b64(&bytes)).unwrap(), bytes);
    assert!(unbase64("a*b").is_err());
}

#[test]
fn box_uvs_are_metres_along_the_strongest_normal_axis() {
    let mesh = SceneMesh {
        positions: vec![[1000.0, 2000.0, 3000.0]; 3],
        normals: vec![[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        triangles: vec![[0, 1, 2]],
        uvs: Vec::new(),
        cutout: None,
        uvs1: Vec::new(),
        occlusion: None,
    };
    assert_eq!(box_uvs(&mesh), vec![[1.0, -2.0], [-2.0, 3.0], [1.0, 3.0]]);
}

#[test]
fn glb_embeds_the_images_and_tiles_them() {
    let out = run(&textured(), "glb").unwrap();
    let data = &out.files[0].data;
    let len = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
    let doc: Value = serde_json::from_slice(&data[20..20 + len]).unwrap();
    assert_eq!(
        doc["images"].as_array().unwrap().len(),
        3,
        "the unused set stays out"
    );
    assert_eq!(doc["extensionsUsed"], json!(["KHR_texture_transform"]));
    let oak = doc["materials"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == "Eik")
        .unwrap();
    let color = &oak["pbrMetallicRoughness"]["baseColorTexture"];
    assert_eq!(
        color["extensions"]["KHR_texture_transform"]["scale"],
        json!([2.0, 2.0])
    );
    assert!(oak["pbrMetallicRoughness"]["metallicRoughnessTexture"].is_object());
    assert_eq!(oak["normalTexture"]["scale"], json!(0.5));
    let steel = doc["materials"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == "Staal")
        .unwrap();
    assert!(steel["pbrMetallicRoughness"]["baseColorTexture"].is_null());
    let prims: Vec<&Value> = doc["meshes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| &m["primitives"][0])
        .collect();
    assert!(prims[0]["attributes"]["TEXCOORD_0"].is_u64());
    assert!(prims[1]["attributes"]["TEXCOORD_0"].is_null());
    let image_view = doc["images"][0]["bufferView"].as_u64().unwrap() as usize;
    let view = &doc["bufferViews"][image_view];
    let at = 20 + len + 8 + view["byteOffset"].as_u64().unwrap() as usize;
    assert_eq!(&data[at..at + JPG.len()], JPG);
}

/// Every stored file of a zip: name and data, each starting on 64 bytes.
pub(super) fn zip_files(data: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    let mut at = 0;
    while data[at..at + 4] == *b"PK\x03\x04" {
        let size = u32::from_le_bytes(data[at + 18..at + 22].try_into().unwrap()) as usize;
        let name_len = u16::from_le_bytes(data[at + 26..at + 28].try_into().unwrap()) as usize;
        let extra = u16::from_le_bytes(data[at + 28..at + 30].try_into().unwrap()) as usize;
        let start = at + 30 + name_len + extra;
        assert_eq!(start % 64, 0);
        let name = String::from_utf8(data[at + 30..at + 30 + name_len].to_vec()).unwrap();
        files.push((name, data[start..start + size].to_vec()));
        at = start + size;
    }
    files
}

#[test]
fn usdz_carries_the_images_and_reads_them_through_one_tiling() {
    let out = run(&textured(), "usdz").unwrap();
    let files = zip_files(&out.files[0].data);
    let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "model.usda",
            "textures/t1_color.jpg",
            "textures/t1_normal.png",
            "textures/t1_roughness.jpg"
        ]
    );
    assert_eq!(files[2].1, PNG);
    let layer = String::from_utf8(files[0].1.clone()).unwrap();
    assert!(layer.contains("texCoord2f[] primvars:st = [("));
    assert_eq!(
        layer.matches("primvars:st").count(),
        1,
        "only the textured part"
    );
    assert!(layer
        .contains("color3f inputs:diffuseColor.connect = </cubes/Materials/m1/Color.outputs:rgb>"));
    assert!(layer
        .contains("float inputs:roughness.connect = </cubes/Materials/m1/Roughness.outputs:g>"));
    assert!(
        layer.contains("normal3f inputs:normal.connect = </cubes/Materials/m1/Normal.outputs:rgb>")
    );
    assert!(layer.contains("float inputs:rotation = -90"));
    assert!(layer.contains("float2 inputs:scale = (2, 2)"));
    assert!(layer.contains("asset inputs:file = @textures/t1_color.jpg@"));
    assert!(layer.contains("float4 inputs:scale = (1, 0.6, 1, 1)"));
}

#[test]
fn a_bad_texture_is_an_error() {
    let mut v = textured();
    v["parts"][0]["texture"] = json!("walnut");
    assert!(run(&v, "glb")
        .unwrap_err()
        .contains("no texture \"walnut\""));
    let mut v = textured();
    v["textures"][0]["baseColor"]["mime"] = json!("image/webp");
    assert!(run(&v, "glb").unwrap_err().contains("image/webp"));
    let mut v = textured();
    v["textures"][0]["normal"]["data"] = json!(b64(JPG));
    assert!(run(&v, "glb").unwrap_err().contains("not a image/png"));
}

#[test]
fn a_set_without_images_is_a_plain_look() {
    let mut v = textured();
    v["textures"] = json!([{ "id": "oak", "urls": { "baseColor": "/oak.jpg" } }]);
    let out = run(&v, "glb").unwrap();
    let data = &out.files[0].data;
    let len = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
    let doc: Value = serde_json::from_slice(&data[20..20 + len]).unwrap();
    assert!(doc["images"].is_null());
    assert!(doc["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"].is_null());
}
