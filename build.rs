fn main() {
    println!("cargo:rerun-if-changed=src/macos/bridge.m");
    println!("cargo:rerun-if-changed=src/macos/modifier_shortcut.h");
    println!("cargo:rerun-if-changed=src/macos/modifier_shortcut.m");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }

    cc::Build::new()
        .file("src/macos/bridge.m")
        .file("src/macos/modifier_shortcut.m")
        .flag("-fobjc-arc")
        .flag("-mmacosx-version-min=13.0")
        .compile("soletrando_macos");
    for framework in [
        "AppKit",
        "ApplicationServices",
        "AudioToolbox",
        "AVFoundation",
        "Carbon",
        "CoreMedia",
        "ServiceManagement",
    ] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}
