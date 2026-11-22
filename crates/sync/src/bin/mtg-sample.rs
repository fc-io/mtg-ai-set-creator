//! Packaging the downloadable sample set, for `script/package-sample` and
//! `script/publish-sample` (`docs/sample-set.md`). Built from `crates/sync`
//! alone, so it builds quickly and without GPUI.
//!
//!   mtg-sample package <set-dir> <out-dir> <version>
//!   mtg-sample field <manifest.json> <key>

use std::path::PathBuf;

const USAGE: &str = "usage: mtg-sample package <set-dir> <out-dir> <version> | field <manifest.json> <key>";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["package", set, out, version] => package(set, out, version),
        ["field", manifest, key] => field(manifest, key),
        _ => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    };
    if let Err(err) = result {
        eprintln!("mtg-sample: {err:#}");
        std::process::exit(1);
    }
}

fn package(set: &str, out: &str, version: &str) -> anyhow::Result<()> {
    let version: u32 = version.parse().map_err(|_| anyhow::anyhow!("{version} isn't a version number"))?;
    let (zip, manifest) = sync::sample::pack::pack(&PathBuf::from(set), &PathBuf::from(out), version)?;
    println!(
        "{}: {} ({}), {} files, {:.1} MB, sha256 {}",
        zip.display(),
        manifest.set_name,
        manifest.set_code,
        manifest.files,
        manifest.size as f64 / 1e6,
        manifest.sha256
    );
    Ok(())
}

fn field(manifest: &str, key: &str) -> anyhow::Result<()> {
    let manifest = sync::sample::Manifest::read(&PathBuf::from(manifest))?;
    let value = serde_json::to_value(&manifest)?;
    match &value[key] {
        serde_json::Value::String(text) => println!("{text}"),
        serde_json::Value::Null => anyhow::bail!("the manifest has no {key}"),
        other => println!("{other}"),
    }
    Ok(())
}
