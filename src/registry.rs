use crate::{
    Error, ModelBackend,
    cli::Launcher,
    hash, inputs,
    policy::{Policy, Source, valid_id},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[cfg(unix)]
type Account = u32;
#[cfg(windows)]
type Account = String;

#[cfg(unix)]
fn account() -> Result<Account, Error> {
    Ok(nix::unistd::Uid::current().as_raw())
}
#[cfg(windows)]
use crate::windows::account;

#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Assignment {
    pub id: String,
    pub version: String,
    pub policy_sha256: String,
    pub project: PathBuf,
    pub uid: Account,
}

pub struct Installed {
    pub launcher: Option<Launcher>,
    pub home: PathBuf,
    pub manifest: Vec<u8>,
    pub policy: Policy,
    pub raw: Vec<u8>,
    pub assignment: Assignment,
    pub assets: BTreeMap<String, Vec<u8>>,
}

pub fn publish(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let dir = path.parent().ok_or(Error::Storage)?;
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path).map_err(|_| Error::Storage)?;
    #[cfg(unix)]
    fs::File::open(dir)?.sync_all()?;
    Ok(())
}

pub fn assignment_file(home: &Path, id: &str) -> PathBuf {
    home.join("assignments").join(format!("{id}.json"))
}

fn parse(raw: &[u8], backend: &impl ModelBackend) -> Result<Policy, Error> {
    let policy: Policy = serde_yaml::from_slice(raw).map_err(|_| Error::Policy)?;
    policy.validate()?;
    backend.validate(&policy)?;
    Ok(policy)
}

fn manifest(
    home: &Path,
    raw: &[u8],
    assets: &BTreeMap<String, Vec<u8>>,
    kind: crate::policy::Backend,
) -> Result<(Vec<u8>, Option<Launcher>), Error> {
    let files: BTreeMap<_, _> = assets
        .iter()
        .map(|(name, data)| (name, hash(data)))
        .collect();
    let mut value = json!({"schema_version":1,"policy_sha256":hash(raw),"assets":files,
        "instructions_sha256":hash(include_bytes!("engine.rs")),
        "normalization_sha256":hash(include_bytes!("inputs.rs")),
        "comparison_sha256":hash(include_bytes!("compare.rs")),"adapter_sha256":crate::providers::adapter_hash(kind)});
    let launcher = if matches!(
        kind,
        crate::policy::Backend::ClaudeCode | crate::policy::Backend::GeminiCli
    ) {
        let launcher = Launcher::resolve(home, kind)?;
        value["launcher"] = launcher.fingerprint()?;
        Some(launcher)
    } else {
        None
    };
    Ok((value.to_string().into_bytes(), launcher))
}

fn resources(policy: &Policy) -> Vec<(String, String)> {
    let caps = &policy.model.capabilities;
    caps.skills
        .iter()
        .map(|id| (format!("skill.{id}"), format!("skills/{id}/SKILL.md")))
        .chain(
            caps.mcp_servers
                .iter()
                .map(|id| (format!("mcp.{id}"), format!("mcp/{id}.url"))),
        )
        .collect()
}

pub fn register(
    home: &Path,
    file: &Path,
    project: &Path,
    replace: bool,
    backend: &impl ModelBackend,
) -> Result<Value, Error> {
    let file = file.canonicalize().map_err(|_| Error::Policy)?;
    let base = file.parent().ok_or(Error::Policy)?;
    let raw = fs::read(&file)?;
    let policy = parse(&raw, backend)?;
    let project = project.canonicalize().map_err(|_| Error::Policy)?;
    fs::create_dir_all(home)?;
    if !project.is_dir() || home.canonicalize()?.starts_with(&project) {
        return Err(Error::Policy);
    }
    let dest = assignment_file(home, &policy.id);
    let mut assets = BTreeMap::new();
    for input in &policy.inputs {
        let path = match &input.source {
            Source::Capture { command, .. } => Path::new(&command[0]),
            Source::Policy { path } => path,
            Source::Direct {} => continue,
        };
        {
            let resolved = base.join(path).canonicalize().map_err(|_| Error::Policy)?;
            if path.is_absolute() || !resolved.starts_with(base) || !resolved.is_file() {
                return Err(Error::Policy);
            }
            let data = if matches!(input.source, Source::Policy { .. }) {
                let data = inputs::read_bounded(&resolved, input.checks.max_bytes())
                    .map_err(|_| Error::Policy)?;
                inputs::normalize(&data, &input.checks).map_err(|_| Error::Policy)?;
                data
            } else {
                fs::read(resolved)?
            };
            assets.insert(input.id.clone(), data);
        }
    }
    for (key, relative) in resources(&policy) {
        let dir = home
            .join("capabilities")
            .canonicalize()
            .map_err(|_| Error::Unsupported)?;
        let file = dir
            .join(relative)
            .canonicalize()
            .map_err(|_| Error::Unsupported)?;
        if !file.starts_with(&dir) {
            return Err(Error::Unsupported);
        }
        let text = fs::read_to_string(file).map_err(|_| Error::Unsupported)?;
        if text.trim().is_empty() {
            return Err(Error::Unsupported);
        }
        if key.starts_with("mcp.") {
            crate::codex::endpoint(text.trim())?;
        }
        assets.insert(key, text.into_bytes());
    }
    let evidence = &policy.evidence.directory;
    fs::create_dir_all(evidence)?;
    if evidence.canonicalize()?.starts_with(&project) {
        return Err(Error::Policy);
    }
    tempfile::tempfile_in(evidence)?;
    let (manifest, _) = manifest(home, &raw, &assets, policy.model.backend)?;
    let version = hash(&manifest);
    let _guard = crate::evidence::lock_registry(home)?;
    let a = Assignment {
        id: policy.id.clone(),
        policy_sha256: hash(&raw),
        version,
        project,
        uid: account()?,
    };
    let binding = serde_json::to_vec(&a).map_err(|_| Error::Policy)?;
    if dest.exists() && fs::read(&dest)? != binding && !replace {
        return Err(Error::Conflict);
    }
    let dir = home.join("versions").join(&a.version);
    for (id, data) in assets {
        publish(&dir.join(format!("{id}.asset")), &data)?;
    }
    publish(&dir.join("policy.yaml"), &raw)?;
    publish(&dir.join("manifest.json"), &manifest)?;
    publish(&dest, &binding)?;
    let direct: Vec<_> = policy
        .inputs
        .iter()
        .filter(|i| matches!(i.source, Source::Direct {}))
        .map(|i| &i.id)
        .collect();
    Ok(
        json!({"schema_version":1,"policy":a.id,"policy_version":a.version,"direct_inputs":direct,"project":a.project}),
    )
}

pub fn load(home: &Path, id: &str, backend: &impl ModelBackend) -> Result<Installed, Error> {
    if !valid_id(id) {
        return Err(Error::Args);
    }
    let a: Assignment =
        serde_json::from_slice(&fs::read(assignment_file(home, id)).map_err(|_| Error::Policy)?)
            .map_err(|_| Error::Policy)?;
    if a.id != id || !valid_id(&a.version) || a.uid != account()? {
        return Err(Error::Policy);
    }
    let dir = home.join("versions").join(&a.version);
    let raw = fs::read(dir.join("policy.yaml")).map_err(|_| Error::Integrity)?;
    let installed_manifest = fs::read(dir.join("manifest.json")).map_err(|_| Error::Integrity)?;
    if hash(&raw) != a.policy_sha256 || hash(&installed_manifest) != a.version {
        return Err(Error::Integrity);
    }
    let policy = parse(&raw, backend)?;
    if policy.id != id {
        return Err(Error::Policy);
    }
    let mut assets = BTreeMap::new();
    for input in &policy.inputs {
        if !matches!(input.source, Source::Direct {}) {
            assets.insert(
                input.id.clone(),
                fs::read(dir.join(format!("{}.asset", input.id))).map_err(|_| Error::Integrity)?,
            );
        }
    }
    for (key, _) in resources(&policy) {
        let data = fs::read(dir.join(format!("{key}.asset"))).map_err(|_| Error::Integrity)?;
        assets.insert(key, data);
    }
    let (expected, launcher) = manifest(home, &raw, &assets, policy.model.backend)?;
    if expected != installed_manifest {
        return Err(Error::Integrity);
    }
    Ok(Installed {
        launcher,
        home: home.to_owned(),
        manifest: installed_manifest,
        policy,
        raw,
        assignment: a,
        assets,
    })
}
