//! Create standalone examples in a fresh directory, without modifying an existing policy.
use image::{Rgb, RgbImage};
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::Builder::new().prefix("judge-demo-").tempdir()?;
    let root = dir.path().canonicalize()?;
    let path = serde_json::to_string(&root.join("evidence"))?;
    let draw = |fill: [u8; 3]| {
        RgbImage::from_fn(512, 384, |x, y| {
            let d = (x as i32 - 256).pow(2) + (y as i32 - 192).pow(2);
            Rgb(if d < 120 * 120 { fill } else { [255, 255, 255] })
        })
    };
    for (id, template) in [
        ("example", include_str!("policy.yaml")),
        ("states", include_str!("states.yaml")),
    ] {
        let policy = root.join("policies").join(id);
        fs::create_dir_all(&policy)?;
        fs::write(
            policy.join("policy.yaml"),
            template.replace("EVIDENCE_PATH", &path),
        )?;
        draw([0, 72, 225]).save(policy.join("reference.png"))?;
    }
    let report = root.join("policies/frame-report");
    fs::create_dir_all(&report)?;
    fs::write(
        report.join("policy.yaml"),
        include_str!("frame-report.yaml").replace("EVIDENCE_PATH", &path),
    )?;
    fs::write(report.join("budget.json"), include_str!("budget.json"))?;
    fs::write(root.join("profile.json"), include_str!("profile.json"))?;
    fs::write(root.join("summary.md"), include_str!("summary.md"))?;
    RgbImage::new(32, 32).save(root.join("wrong-size.png"))?;
    draw([224, 35, 26]).save(root.join("screenshot.png"))?;
    draw([0, 72, 225]).save(root.join("match.png"))?;
    println!("{}", dir.keep().display());
    Ok(())
}
