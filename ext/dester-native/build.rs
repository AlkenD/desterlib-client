use std::{env, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=TARGET");

    let target = env::var("TARGET").expect("TARGET is not set");
    let target_os = env::var("CARGO_CFG_TARGET_OS").expect("CARGO_CFG_TARGET_OS is not set");
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").expect("CARGO_CFG_TARGET_ARCH is not set");

    println!("cargo:warning=Building dester-native for {target}");

    match target_os.as_str() {
        "macos" => build_apple("macos", "macos-arm64_x86_64", false),

        "ios" => {
            let simulator = target.ends_with("-sim");

            let slice = if simulator {
                "ios-arm64_x86_64-simulator"
            } else {
                "ios-arm64"
            };

            build_apple("ios", slice, true);
        }

        // Android uses Java + the LibVLC AAR.
        "android" => {
            println!("cargo:rerun-if-changed=java");
            println!("cargo:rerun-if-changed=scripts/build-java.sh");
            println!("cargo:rerun-if-changed=scripts/android");
            println!("cargo:rerun-if-changed=../../vendor/android");
        }

        // Windows uses dynamically loaded libvlc.dll.
        "windows" => {
            if target_arch != "x86_64" {
                panic!(
                    "Windows LibVLC is currently available only for x86_64; \
                     requested target: {target}"
                );
            }

            build_windows();
        }

        // Linux backend will use the system/bundled LibVLC runtime.
        "linux" => {
            println!("cargo:rerun-if-changed=../../vendor/linux");
        }

        other => {
            panic!("Unsupported dester-native target OS: {other}");
        }
    }
}

fn build_apple(platform: &str, slice: &str, is_ios: bool) {
    let manifest =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR is not set"));

    println!("cargo:rerun-if-changed=apple");

    let framework = manifest
        .join("../../vendor/VLCKit.xcframework")
        .join(slice)
        .canonicalize()
        .unwrap_or_else(|_| panic!("Missing VLCKit XCFramework slice for {platform}: {slice}"));

    let mut build = cc::Build::new();

    build
        .file("apple/PlayerBackend.m")
        .flag("-fobjc-arc")
        .flag("-F")
        .flag(framework.to_str().expect("Invalid framework path"));

    build.compile("desterplayer");

    // Resolve the declared VLCKit XCFramework dependency.
    nsh_native_deps::link_declared().expect("Failed to link Apple native dependencies");

    if is_ios {
        println!("cargo:rustc-link-lib=framework=UIKit");
        println!("cargo:rustc-link-arg=-ObjC");
    }
}

fn build_windows() {
    println!("cargo:rerun-if-changed=windows");

    println!("cargo:rustc-link-lib=d3d11");
    println!("cargo:rustc-link-lib=dxgi");
    println!("cargo:rustc-link-lib=dcomp");
    println!("cargo:rustc-link-lib=dxguid");
}
