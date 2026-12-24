//! Gives the program its icon on Windows, where it is part of the program's file.

fn main() {
    let folder = "../../packaging/windows";
    println!("cargo::rerun-if-changed={folder}");
    let icon = embed_resource::compile(format!("{folder}/icon.rc"), embed_resource::ParamsIncludeDirs([folder]));
    if let Err(e) = icon.manifest_optional() {
        println!("cargo::warning=The program has no icon: {e}");
    }
}
