use std::{env, path::PathBuf};

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let target = env::var("TARGET").unwrap();

    let (slice, is_ios) = if target.contains("apple-ios") {
        let slice = if target.ends_with("-sim") {
            "ios-arm64_x86_64-simulator"
        } else {
            "ios-arm64"
        };
        (slice, true)
    } else {
        ("macos-arm64_x86_64", false)
    };

    let fw_dir = manifest
        .join("../../vendor/VLCKit.xcframework")
        .join(slice)
        .canonicalize()
        .unwrap_or_else(|_| panic!("VLCKit.xcframework slice missing: {slice}"));

    let mut build = cc::Build::new();
    build
        .file("apple/PlayerBackend.m")
        .flag("-fobjc-arc")
        .flag("-F")
        .flag(fw_dir.to_str().unwrap());

    build.compile("desterplayer");

    nsh_native_deps::link_declared().unwrap();

    if is_ios {
        println!("cargo:rustc-link-lib=framework=UIKit");
        println!("cargo:rustc-link-arg=-ObjC");
    }
}
