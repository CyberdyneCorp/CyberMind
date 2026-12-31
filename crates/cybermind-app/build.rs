//! Puts the icon into the Windows program; it does nothing for other systems.

fn main() {
    println!("cargo:rerun-if-changed=../../packaging/windows/CyberMind.ico");
    embed_resource::compile("../../packaging/windows/CyberMind.rc", embed_resource::NONE)
        .manifest_required()
        .expect("the icon can be put into the program");
}
