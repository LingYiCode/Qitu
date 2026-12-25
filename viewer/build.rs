// SPDX-License-Identifier: AGPL-3.0-only
#[path = "src/manager/art.rs"]
mod art;
#[path = "src/organizer/visual.rs"]
mod visual;
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        art::build();
        println!("cargo:rerun-if-changed=src/QituView.rc");
        println!("cargo:rerun-if-changed=src/QituView.ico");
        // Both Windows binaries share the same application icon.
        embed_resource::compile(
            "src/QituView.rc",
            embed_resource::ParamsIncludeDirs(["src"]),
        )
        .manifest_required()
        .expect("failed to embed the Qitu icon");
    }
}
