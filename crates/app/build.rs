//! Gives the program its icon on Windows, where it is part of the program's file. A nightly has another.

fn main() {
    let folder = "../../packaging/windows";
    println!("cargo::rerun-if-changed={folder}");
    println!("cargo::rerun-if-env-changed=ECAD_ICON");
    let name = std::env::var("ECAD_ICON").unwrap_or("icon".into());
    let icon = embed_resource::compile(
        format!("{folder}/{name}.rc"),
        embed_resource::ParamsIncludeDirs([folder]),
    );
    if let Err(e) = icon.manifest_optional() {
        println!("cargo::warning=The program has no icon: {e}");
    }
}
