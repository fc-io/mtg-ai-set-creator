//! Rebuilds the crate when the default template changes: it is built into
//! the binary (`include_dir!`), which doesn't tell Cargo about new files.

fn main() {
    println!("cargo:rerun-if-changed=template-default");
}
