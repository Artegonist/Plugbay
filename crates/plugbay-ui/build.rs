use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=../../platform/macos");
    println!("cargo:rerun-if-changed=../../packaging/macos/MenuBar-Info.plist");
    println!("cargo:rerun-if-env-changed=DEVELOPER_DIR");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos")
        || env::var_os("CARGO_FEATURE_GUI").is_none()
    {
        return;
    }
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let package = root.join("platform/macos");
    let scratch = root.join("target/macos-native");
    let swift = |extra: &[&str]| {
        let mut command = Command::new("swift");
        command.args(["build", "--configuration", "release", "--package-path"]);
        command.arg(&package).arg("--scratch-path").arg(&scratch);
        command.args(extra);
        if env::var_os("DEVELOPER_DIR").is_none()
            && std::path::Path::new("/Applications/Xcode.app/Contents/Developer").is_dir()
        {
            command.env(
                "DEVELOPER_DIR",
                "/Applications/Xcode.app/Contents/Developer",
            );
        }
        command
            .output()
            .expect("Xcode/SwiftPM is required for the macOS Menu Bar; see MACOS_CODEC_ENGINE.md")
    };
    let build = swift(&[]);
    assert!(
        build.status.success(),
        "macOS Menu Bar build failed:\n{}\n{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    let path = swift(&["--show-bin-path"]);
    assert!(
        path.status.success(),
        "SwiftPM did not report its product path"
    );
    let binary =
        PathBuf::from(String::from_utf8(path.stdout).unwrap().trim()).join("PlugbayMenuBar");
    assert!(binary.is_file(), "Missing Menu Bar executable");
    let bundle = scratch.join("PlugbayMenuBar.app/Contents");
    std::fs::create_dir_all(bundle.join("MacOS")).expect("Menu Bar bundle directory");
    let executable = bundle.join("MacOS/PlugbayMenuBar");
    std::fs::copy(&binary, &executable).expect("Menu Bar executable");
    std::fs::copy(
        root.join("packaging/macos/MenuBar-Info.plist"),
        bundle.join("Info.plist"),
    )
    .expect("Menu Bar usage descriptions");
    let signed = Command::new("codesign")
        .args(["--force", "--sign", "-"])
        .arg(bundle.parent().unwrap())
        .status()
        .expect("codesign");
    assert!(signed.success(), "Menu Bar ad-hoc signing failed");
    println!(
        "cargo:rustc-env=PLUGBAY_MENUBAR_BIN={}",
        executable.display()
    );
}
