// SPDX-License-Identifier: AGPL-3.0-only
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=src/QituView.rc");
        println!("cargo:rerun-if-changed=src/QituView.ico");
        embed_resource::compile(
            "src/QituView.rc",
            embed_resource::ParamsIncludeDirs(["src"]),
        )
        .manifest_required()
        .expect("failed to embed QituView icon");
    }
}
