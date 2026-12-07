use serde_json::{json, Value};

use super::write_mesh_json;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n0000";

fn b64(bytes: &[u8]) -> String {
    crate::drawing::base64(bytes)
}

/// The cube fixture with a uv per vertex (`u` = i/23, `v` = 1 - i/23), a
/// photo laid on those uvs with leaves cut out, and a second cube without uvs.
fn photo(with_uvs: bool) -> Value {
    let text = std::fs::read_to_string(format!(
        "{}/fixtures/mesh_cube.view.json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let mut v: Value = serde_json::from_str(&text).unwrap();
    if with_uvs {
        let n = v["solids"][0]["mesh"]["vertices"].as_array().unwrap().len();
        let uvs: Vec<Value> = (0..n)
            .map(|i| json!([i as f64 / (n - 1) as f64, 1.0 - i as f64 / (n - 1) as f64]))
            .collect();
        v["solids"][0]["mesh"]["uvs"] = json!(uvs);
    }
    v["textures"] = json!([{
        "id": "leaf", "mapping": "uv", "alphaCutoff": 0.4, "repeat": 3.0, "rotationDeg": 30.0,
        "baseColor": { "mime": "image/png", "data": b64(PNG) },
    }]);
    v["parts"] = json!([
        { "id": "a", "solid": "cube", "material": "Blad", "color": "#ffffff", "texture": "leaf" },
    ]);
    v
}

fn run(view: &Value, format: &str) -> Vec<u8> {
    let options = json!({ "format": format, "name": "plant" });
    write_mesh_json(&view.to_string(), &options.to_string())
        .unwrap()
        .files
        .remove(0)
        .data
}

fn glb_doc(data: &[u8]) -> Value {
    let len = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&data[20..20 + len]).unwrap()
}

fn usda(data: &[u8]) -> String {
    let text = String::from_utf8_lossy(data);
    let start = text.find("#usda").unwrap();
    text[start..].to_string()
}

#[test]
fn glb_lays_a_uv_texture_on_the_mesh_uvs_untiled_and_cut_out() {
    let data = run(&photo(true), "glb");
    let doc = glb_doc(&data);
    let leaf = &doc["materials"][0];
    assert_eq!(leaf["alphaMode"], "MASK");
    assert_eq!(leaf["alphaCutoff"], json!(0.4));
    assert_eq!(leaf["doubleSided"], json!(true));
    let color = &leaf["pbrMetallicRoughness"]["baseColorTexture"];
    assert!(color["index"].is_u64());
    assert!(
        color.get("extensions").is_none(),
        "no tiling on a uv texture"
    );
    assert!(doc.get("extensionsUsed").is_none());
    let at = doc["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"]
        .as_u64()
        .unwrap() as usize;
    let accessor = &doc["accessors"][at];
    assert_eq!(accessor["componentType"], json!(5126));
    let view = &doc["bufferViews"][accessor["bufferView"].as_u64().unwrap() as usize];
    let json_len = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
    let bin = &data[20 + json_len + 8..];
    let start = view["byteOffset"].as_u64().unwrap_or(0) as usize
        + accessor["byteOffset"].as_u64().unwrap_or(0) as usize;
    let float =
        |k: usize| f32::from_le_bytes(bin[start + 4 * k..start + 4 * k + 4].try_into().unwrap());
    let n = accessor["count"].as_u64().unwrap() as usize;
    assert_eq!(n, 24);
    assert_eq!(
        [float(0), float(1)],
        [0.0, 1.0],
        "v as given, glTF counts it down"
    );
    assert!((float(2) - 1.0 / 23.0).abs() < 1e-6);
    assert!((float(3) - 22.0 / 23.0).abs() < 1e-6);
}

#[test]
fn usdz_reads_st_from_below_and_opacity_from_the_colour_alpha() {
    let text = usda(&run(&photo(true), "usdz"));
    assert!(text.contains("texCoord2f[] primvars:st = [(0, 0), (0.04348, 0.04348),"));
    assert!(text.contains("float inputs:opacity.connect = </plant/Materials/m1/Color.outputs:a>"));
    assert!(text.contains("float inputs:opacityThreshold = 0.4"));
    assert!(text.contains("float outputs:a"));
    assert!(text.contains("float2 inputs:scale = (1, 1)"));
    assert!(text.contains("float inputs:rotation = 0"));
}

#[test]
fn a_uv_texture_on_a_solid_without_uvs_is_the_plain_look() {
    let doc = glb_doc(&run(&photo(false), "glb"));
    assert!(doc["materials"][0]["pbrMetallicRoughness"]
        .get("baseColorTexture")
        .is_none());
    assert!(doc.get("images").is_none());
}

#[test]
fn an_alpha_cutoff_without_a_colour_map_is_left_off() {
    let mut view = photo(true);
    view["textures"][0]["normal"] = view["textures"][0]["baseColor"].take();
    view["textures"][0]
        .as_object_mut()
        .unwrap()
        .remove("baseColor");
    let doc = glb_doc(&run(&view, "glb"));
    assert!(doc["materials"][0].get("alphaMode").is_none());
}
