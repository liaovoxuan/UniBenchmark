// 启用 ai feature 时链接 llama.cpp 静态库与桥接层（先运行 ai/scripts/build_llama.sh）
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../assets/reference/UB-REF-M4-v1.json");
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_AI");
    if std::env::var("CARGO_FEATURE_AI").is_ok() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
        let ai = root.join("ai");
        let bridge = ai.join("bridge");
        let build = ai.join("build");
        let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
        let needed = if target_os == "windows" { "libub_ai_bridge_win.a" }
            else if target_os == "android" { "libub_ai_bridge_android.a" }
            else { "libub_ai_bridge.a" };
        if !bridge.join(needed).exists() {
            panic!("AI feature enabled but {needed} missing — run ai/scripts/build_llama*.sh first");
        }
        println!("cargo:rustc-link-search=native={}", bridge.display());
        let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
        if target_os == "windows" {
            let wbuild = ai.join("build-windows");
            for sub in ["src", "ggml/src", "ggml/src/ggml-cpu"] {
                println!("cargo:rustc-link-search=native={}", wbuild.join(sub).display());
            }
            println!("cargo:rustc-link-lib=static=ub_ai_bridge_win");
            println!("cargo:rustc-link-lib=static=llama");
            println!("cargo:rustc-link-lib=static=ggml");
            println!("cargo:rustc-link-lib=static=ggml-base");
            println!("cargo:rustc-link-lib=static=ggml-cpu");
            println!("cargo:rustc-link-lib=psapi");
            println!("cargo:rustc-link-lib=advapi32");
            // 静态链接 libstdc++/winpthread：消除 mingw 运行时 DLL 依赖
            if let Ok(out) = std::process::Command::new("x86_64-w64-mingw32-g++")
                .arg("-print-file-name=libstdc++.a").output() {
                let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if let Some(dir) = std::path::Path::new(&p).parent() {
                    println!("cargo:rustc-link-search=native={}", dir.display());
                }
            }
            println!("cargo:rustc-link-lib=static=stdc++");
            println!("cargo:rustc-link-lib=static=winpthread");
        } else if target_os == "macos" {
            for sub in ["src", "ggml/src", "ggml/src/ggml-blas", "ggml/src/ggml-metal", "ggml/src/ggml-cpu"] {
                println!("cargo:rustc-link-search=native={}", build.join(sub).display());
            }
            println!("cargo:rustc-link-lib=static=ub_ai_bridge");
            println!("cargo:rustc-link-lib=static=llama");
            println!("cargo:rustc-link-lib=static=ggml");
            println!("cargo:rustc-link-lib=static=ggml-base");
            println!("cargo:rustc-link-lib=static=ggml-cpu");
            println!("cargo:rustc-link-lib=static=ggml-metal");
            println!("cargo:rustc-link-lib=static=ggml-blas");
            println!("cargo:rustc-link-lib=framework=Metal");
            println!("cargo:rustc-link-lib=framework=MetalKit");
            println!("cargo:rustc-link-lib=framework=Foundation");
            println!("cargo:rustc-link-lib=framework=Accelerate");
            println!("cargo:rustc-link-lib=c++");
        } else if target_os == "android" {
            // Android：CPU 后端，llama 静态库在 ai/build-android（扁平），桥接独立命名避免与 macOS 冲突
            let abuild = ai.join("build-android");
            println!("cargo:rustc-link-search=native={}", abuild.display());
            println!("cargo:rustc-link-lib=static=ub_ai_bridge_android");
            println!("cargo:rustc-link-lib=static=llama");
            println!("cargo:rustc-link-lib=static=ggml");
            println!("cargo:rustc-link-lib=static=ggml-base");
            println!("cargo:rustc-link-lib=static=ggml-cpu");
            println!("cargo:rustc-link-lib=c++_shared");
        } else {
            for sub in ["src", "ggml/src", "ggml/src/ggml-cpu"] {
                println!("cargo:rustc-link-search=native={}", build.join(sub).display());
            }
            println!("cargo:rustc-link-lib=static=ub_ai_bridge");
            println!("cargo:rustc-link-lib=static=llama");
            println!("cargo:rustc-link-lib=static=ggml");
            println!("cargo:rustc-link-lib=static=ggml-base");
            println!("cargo:rustc-link-lib=static=ggml-cpu");
            println!("cargo:rustc-link-lib=stdc++");
            println!("cargo:rustc-link-lib=pthread");
            println!("cargo:rustc-link-lib=gomp");
        }
        println!("cargo:rerun-if-changed={}", bridge.join("libub_ai_bridge.a").display());
        println!("cargo:rerun-if-changed={}", bridge.join("ub_ai_build_info.json").display());
    }
}