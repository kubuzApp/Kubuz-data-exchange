use serde_json::{json, Value};

use super::{tests_textures::zip_files, write_mesh_json};

fn b64(bytes: &[u8]) -> String {
    crate::drawing::base64(bytes)
}

/// The fixture cube with UVs from x and y and a 4 × 2 mask with two holes.
fn perforated(uvs: usize) -> Value {
    let text = std::fs::read_to_string(format!(
        "{}/fixtures/mesh_cube.view.json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let mut v: Value = serde_json::from_str(&text).unwrap();
    let vertices = v["solids"][0]["mesh"]["vertices"]
        .as_array()
        .unwrap()
        .clone();
    let st: Vec<Value> = vertices
        .iter()
        .take(uvs)
        .map(|p| json!([p[0].as_f64().unwrap() / 20.0, p[1].as_f64().unwrap() / 20.0]))
        .collect();
    v["solids"][0]["mesh"]["uvs"] = json!(st);
    v["solids"][0]["cutout"] =
        json!({ "width": 4, "height": 2, "mask": b64(&[1, 0, 1, 1, 1, 1, 0, 1]) });
    v["textures"] = json!([{ "id": "oak", "baseColor": { "mime": "image/png", "data": b64(b"\x89PNG\r\n\x1a\n0000") } }]);
    v["parts"] = json!([{ "id": "a", "solid": "cube", "material": "RVS", "color": "#c0c0c0", "texture": "oak" }]);
    v
}

fn run(view: &Value, format: &str) -> super::MeshOut {
    let options = json!({ "format": format, "name": "plate" });
    write_mesh_json(&view.to_string(), &options.to_string()).unwrap()
}

fn glb_doc(data: &[u8]) -> (Value, Vec<u8>) {
    let len = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
    let doc: Value = serde_json::from_slice(&data[20..20 + len]).unwrap();
    (doc, data[28 + len..].to_vec())
}

/// The alpha of every pixel of a grey-and-alpha PNG with filter 0 rows.
fn png_alpha(png: &[u8]) -> (u32, u32, Vec<u8>) {
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    let w = u32::from_be_bytes(png[16..20].try_into().unwrap());
    let h = u32::from_be_bytes(png[20..24].try_into().unwrap());
    assert_eq!(&png[24..26], &[8, 4], "8-bit grey with alpha");
    let idat_len = u32::from_be_bytes(png[33..37].try_into().unwrap()) as usize;
    assert_eq!(&png[37..41], b"IDAT");
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&png[41..41 + idat_len]).unwrap();
    let alpha = raw
        .chunks(w as usize * 2 + 1)
        .flat_map(|row| row[1..].chunks(2).map(|px| px[1]).collect::<Vec<_>>())
        .collect();
    (w, h, alpha)
}

#[test]
fn glb_punches_the_holes_with_a_mask_on_the_solids_own_uvs() {
    let out = run(&perforated(24), "glb");
    let (doc, bin) = glb_doc(&out.files[0].data);
    let material = &doc["materials"][0];
    assert_eq!(material["alphaMode"], "MASK");
    assert_eq!(material["alphaCutoff"], 0.5);
    assert_eq!(material["doubleSided"], true);
    let color = &material["pbrMetallicRoughness"]["baseColorTexture"];
    assert!(color.get("extensions").is_none(), "the mask is not tiled");
    assert!(material.get("normalTexture").is_none());
    assert_eq!(
        doc["images"].as_array().unwrap().len(),
        1,
        "the oak set is left off"
    );
    assert!(doc.get("extensionsUsed").is_none());
    let texture = color["index"].as_u64().unwrap() as usize;
    let sampler = &doc["samplers"][doc["textures"][texture]["sampler"].as_u64().unwrap() as usize];
    assert_eq!(
        sampler["minFilter"], 9729,
        "no mipmaps, so holes stay open from afar"
    );
    assert_eq!(sampler["wrapS"], 33071);
    let uv = doc["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"]
        .as_u64()
        .unwrap() as usize;
    assert_eq!(doc["accessors"][uv]["count"], 24);
    let uv_view =
        &doc["bufferViews"][doc["accessors"][uv]["bufferView"].as_u64().unwrap() as usize];
    let uv_at = uv_view["byteOffset"].as_u64().unwrap_or(0) as usize;
    let written: Vec<f32> = bin[uv_at..uv_at + 24 * 8]
        .chunks(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    let given = &perforated(24)["solids"][0]["mesh"]["uvs"];
    for (i, pair) in written.chunks(2).enumerate() {
        assert!((pair[0] as f64 - given[i][0].as_f64().unwrap()).abs() < 1e-6);
        assert!(
            (pair[1] as f64 - given[i][1].as_f64().unwrap()).abs() < 1e-6,
            "v counts mask rows down, as written"
        );
    }
    let view = &doc["bufferViews"][doc["images"][0]["bufferView"].as_u64().unwrap() as usize];
    let at = view["byteOffset"].as_u64().unwrap() as usize;
    let png = &bin[at..at + view["byteLength"].as_u64().unwrap() as usize];
    assert_eq!(
        png_alpha(png),
        (4, 2, vec![255, 0, 255, 255, 255, 255, 0, 255])
    );
}

#[test]
fn usdz_reads_the_mask_into_an_opacity_threshold_with_st_from_the_bottom() {
    let out = run(&perforated(24), "usdz");
    let files = zip_files(&out.files[0].data);
    let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names[1..], ["textures/c1.png"]);
    let layer = String::from_utf8(files[0].1.clone()).unwrap();
    assert!(
        layer.contains("float inputs:opacity.connect = </plate/Materials/m1/Cutout.outputs:a>"),
        "{layer}"
    );
    assert!(layer.contains("float inputs:opacityThreshold = 0.5"));
    assert!(layer.contains("asset inputs:file = @textures/c1.png@"));
    assert!(!layer.contains("Tiling"), "the oak set is left off");
    // Vertex 1 is (0, 20): v = 1 from the top is st 0 from the bottom.
    assert!(layer.contains("primvars:st = [(0, 1), (0, 0), "), "{layer}");
}

#[test]
fn a_cutout_without_a_uv_per_vertex_is_left_off_and_named() {
    let out = run(&perforated(23), "glb");
    let (doc, _) = glb_doc(&out.files[0].data);
    assert!(doc["materials"][0].get("alphaMode").is_none());
    assert_eq!(
        doc["images"].as_array().unwrap().len(),
        1,
        "the oak set comes back"
    );
    let report = out.to_json();
    assert_eq!(report["skipped"][0]["id"], "cube cutout");
    assert_eq!(report["skipped"][0]["message"], "23 uvs for 24 vertices");
}

#[test]
fn a_see_through_part_with_holes_keeps_its_web_solid() {
    let mut view = perforated(24);
    view["parts"][0]["opacity"] = json!(0.3);
    let out = run(&view, "glb");
    let (doc, _) = glb_doc(&out.files[0].data);
    let material = &doc["materials"][0];
    assert_eq!(material["alphaMode"], "MASK");
    assert_eq!(material["pbrMetallicRoughness"]["baseColorFactor"][3], 1.0);
    let usdz = run(&view, "usdz");
    let usda = String::from_utf8(
        zip_files(&usdz.files[0].data)
            .into_iter()
            .find(|(name, _)| name.ends_with(".usda") || name.ends_with(".usdc"))
            .unwrap()
            .1,
    )
    .unwrap();
    assert!(!usda.contains("inputs:scale"));
}
