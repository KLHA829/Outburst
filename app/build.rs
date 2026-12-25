fn main() {
    // FFmpeg, ONNX Runtime and the sound model must sit next to the binary for dev runs; the
    // installer ships them via bundle.resources.
    let folders = ["../vendor/ffmpeg/bin", "../vendor/voice", "../models"];
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    // OUT_DIR = target/<profile>/build/<pkg>[/<hash>]/out -> target/<profile>
    if let Some(profile_dir) = out.ancestors().find(|p| p.ends_with("build")).and_then(|p| p.parent()) {
        for dir in folders {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                let name = p.file_name().unwrap().to_string_lossy().to_string();
                if name.ends_with(".dll") || name.ends_with(".onnx") || name == "ffmpeg.exe" {
                    let dst = profile_dir.join(&name);
                    let size = |p: &std::path::Path| p.metadata().map(|m| m.len()).ok();
                    if size(&dst) != size(&p) {
                        let _ = std::fs::copy(&p, dst);
                    }
                }
            }
        }
    }
    for dir in folders {
        println!("cargo:rerun-if-changed={dir}");
    }
    tauri_build::build()
}
