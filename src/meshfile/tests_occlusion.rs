use serde_json::{json, Value};

use super::write_mesh_json;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n0000";
const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 0];

fn b64(bytes: &[u8]) -> String {
    crate::drawing::base64(bytes)
}

/// The cube fixture with a second uv per vertex (`u` = i/23, `v` = i/23), an
/// occlusion map on those, and a plain colour.
fn shaded(with_uvs1: bool, image: &[u8], mime: &str) -> Value {
    let text = std::fs::read_to_string(format!(
        "{}/fixtures/mesh_cube.view.json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let mut v: Value = serde_json::from_str(&text).unwrap();
    if with_uvs1 {
        let n = v["solids"][0]["mesh"]["vertices"].as_array().unwrap().len();
        let uvs: Vec<Value> = (0..n)
            .map(|i| json!([i as f64 / (n - 1) as f64, i as f64 / (n - 1) as f64]))
            .collect();
        v["solids"][0]["mesh"]["uvs1"] = json!(uvs);
    }
    v["solids"][0]["occlusion"] = json!({ "mime": mime, "data": b64(image) });
    v["parts"] = json!([
        { "id": "a", "solid": "cube", "material": "Eik", "color": "#c08040" },
        { "id": "b", "solid": "cube", "material": "Eik", "color": "#c08040", "position": [500, 0, 0] },
    ]);
    v
}

fn run(view: &Value, format: &str, share: bool) -> (Vec<u8>, Vec<String>) {
    let options = json!({ "format": format, "name": "kast", "share": share });
    let out = write_mesh_json(&view.to_string(), &options.to_string()).unwrap();
    let skipped = out.skipped.iter().map(|s| s.1.clone()).collect();
    (out.files.into_iter().next().unwrap().data, skipped)
}

fn glb_doc(data: &[u8]) -> Value {
    let len = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&data[20..20 + len]).unwrap()
}

#[test]
fn glb_lays_the_occlusion_map_on_texcoord_1_shared_or_not() {
    for share in [true, false] {
        let (data, skipped) = run(&shaded(true, PNG, "image/png"), "glb", share);
        assert!(skipped.is_empty(), "{skipped:?}");
        let doc = glb_doc(&data);
        let occlusion = &doc["materials"][0]["occlusionTexture"];
        assert_eq!(occlusion["texCoord"], json!(1));
        let texture = &doc["textures"][occlusion["index"].as_u64().unwrap() as usize];
        assert_eq!(
            texture["sampler"],
            json!(1),
            "clamped, no mipmaps across charts"
        );
        for mesh in doc["meshes"].as_array().unwrap() {
            let attributes = &mesh["primitives"][0]["attributes"];
            assert!(attributes["TEXCOORD_1"].is_u64());
            assert_eq!(
                attributes["TEXCOORD_0"], attributes["TEXCOORD_1"],
                "uv sets are numbered without gaps"
            );
        }
        let meshes = doc["meshes"].as_array().unwrap().len();
        assert_eq!(meshes, if share { 1 } else { 2 });
    }
}

#[test]
fn usdz_reads_the_occlusion_map_on_st1_from_below() {
    let (data, _) = run(&shaded(true, JPEG, "image/jpeg"), "usdz", true);
    let text = String::from_utf8_lossy(&data);
    assert!(text.contains("textures/o1.jpg"));
    let usda = &text[text.find("#usda").unwrap()..];
    assert!(usda.contains("texCoord2f[] primvars:st1 = [(0, 1), (0.04348, 0.95652),"));
    assert!(!usda.contains("primvars:st ="));
    assert!(
        usda.contains("float inputs:occlusion.connect = </kast/Materials/m1/Occlusion.outputs:r>")
    );
    assert!(usda.contains("string inputs:varname = \"st1\""));
    assert!(usda.contains("asset inputs:file = @textures/o1.jpg@"));
}

#[test]
fn an_occlusion_map_without_uvs1_is_left_off_and_named() {
    let (data, skipped) = run(&shaded(false, PNG, "image/png"), "glb", true);
    let doc = glb_doc(&data);
    assert!(doc["materials"][0].get("occlusionTexture").is_none());
    assert!(doc.get("images").is_none());
    assert_eq!(skipped, vec!["no uvs1 for every vertex".to_string()]);
}
