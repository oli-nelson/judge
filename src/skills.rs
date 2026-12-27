use crate::{Error, registry};
use serde_json::{Value, json};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

#[derive(clap::Subcommand)]
pub enum Command {
    /// Copy one or both bundled skills for Codex and Claude Code.
    Install {
        #[arg(value_enum)]
        skill: Option<Name>,
        /// Project installs always include .claude. User installs include it when it exists.
        #[arg(long, value_enum, default_value = "user")]
        scope: Scope,
        /// Replace differing bundled files. Unrelated files are preserved.
        #[arg(long)]
        force: bool,
    },
}

#[derive(clap::ValueEnum, Clone, Copy)]
pub enum Name {
    JudgePolicy,
    JudgeSubmit,
}

#[derive(clap::ValueEnum, Clone, Copy)]
pub enum Scope {
    User,
    Project,
}

struct Bundle {
    name: &'static str,
    files: &'static [(&'static str, &'static [u8])],
}
const POLICY: Bundle = Bundle {
    name: "judge-policy",
    files: &[
        (
            "SKILL.md",
            include_bytes!("../skills/judge-policy/SKILL.md"),
        ),
        (
            "references/example.yaml",
            include_bytes!("../skills/judge-policy/references/example.yaml"),
        ),
        (
            "references/policy.schema.json",
            include_bytes!("../skills/judge-policy/references/policy.schema.json"),
        ),
    ],
};
const SUBMIT: Bundle = Bundle {
    name: "judge-submit",
    files: &[(
        "SKILL.md",
        include_bytes!("../skills/judge-submit/SKILL.md"),
    )],
};

pub fn run(cmd: Command) -> Result<(u8, Value), Error> {
    let Command::Install {
        skill,
        scope,
        force,
    } = cmd;
    let base = match scope {
        Scope::User => env::home_dir().ok_or(Error::Storage)?,
        Scope::Project => env::current_dir()?,
    };
    let mut roots = vec![".agents"];
    match scope {
        Scope::Project => roots.push(".claude"),
        Scope::User => match fs::symlink_metadata(base.join(".claude")) {
            // Let the same preflight reject links, Windows junctions and non-directories.
            Ok(_) => roots.push(".claude"),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        },
    }
    install(&base, &roots, skill, force).map(|result| (0, result))
}

// Preflight the complete selection before any writes. Refuse symlinks even
// with --force, including links in intermediate directories.
fn check(base: &Path, relative: &Path, bytes: &[u8], force: bool) -> Result<bool, Error> {
    let mut path = base.to_owned();
    for component in relative {
        path.push(component);
        let meta = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(true),
            Err(e) => return Err(e.into()),
        };
        #[cfg(windows)]
        if crate::windows::reparse_point(&meta) {
            return Err(Error::SkillConflict);
        }
        if meta.is_symlink() {
            return Err(Error::SkillConflict);
        }
        if path == base.join(relative) {
            if !meta.is_file() {
                return Err(Error::SkillConflict);
            }
            if fs::read(&path)? == bytes {
                return Ok(false);
            }
            if !force {
                return Err(Error::SkillConflict);
            }
        } else if !meta.is_dir() {
            return Err(Error::SkillConflict);
        }
    }
    Ok(true)
}

fn install(base: &Path, roots: &[&str], skill: Option<Name>, force: bool) -> Result<Value, Error> {
    let bundles: &[Bundle] = match skill {
        None => &[POLICY, SUBMIT],
        Some(Name::JudgePolicy) => &[POLICY],
        Some(Name::JudgeSubmit) => &[SUBMIT],
    };
    let mut results = Vec::new();
    let mut changes = Vec::new();
    for root in roots {
        let skills = PathBuf::from(root).join("skills");
        for bundle in bundles {
            let dir = skills.join(bundle.name);
            let mut status = "unchanged";
            for (file, bytes) in bundle.files {
                let relative = dir.join(file);
                if check(base, &relative, bytes, force)? {
                    status = if base.join(&dir).exists() {
                        "updated"
                    } else {
                        "installed"
                    };
                    changes.push((relative, *bytes));
                }
            }
            results.push(json!({"name":bundle.name,"version":env!("CARGO_PKG_VERSION"),"destination":base.join(dir),"status":status}));
        }
    }
    for (relative, bytes) in changes {
        if check(base, &relative, bytes, force)? {
            registry::publish(&base.join(relative), bytes)?
        }
    }
    Ok(json!({"schema_version":1,"skills":results}))
}
