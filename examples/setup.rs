//! Create a standalone example in a fresh directory, without modifying an existing policy.
use image::{Rgb, RgbImage};
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::Builder::new().prefix("judge-demo-").tempdir()?;
    let root = dir.path().canonicalize()?;
    let policy = root.join("policies/example");
    fs::create_dir_all(&policy)?;
    let path = serde_json::to_string(&root.join("evidence"))?;
    fs::write(
        policy.join("policy.yaml"),
        include_str!("policy.yaml").replace("EVIDENCE_PATH", &path),
    )?;
    let draw = |fill: [u8; 3]| {
        RgbImage::from_fn(512, 384, |x, y| {
            let d = (x as i32 - 256).pow(2) + (y as i32 - 192).pow(2);
            Rgb(if d < 120 * 120 { fill } else { [255, 255, 255] })
        })
    };
    draw([0, 72, 225]).save(policy.join("reference.png"))?;
    draw([224, 35, 26]).save(root.join("screenshot.png"))?;
    draw([0, 72, 225]).save(root.join("match.png"))?;
    println!("{}", dir.keep().display());
    Ok(())
}
