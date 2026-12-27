use crate::{
    Error, hash,
    registry::{self, Assignment, Installed},
};
use fs4::{FileExt, TryLockError};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
#[cfg(unix)]
use std::os::unix::fs::DirBuilderExt;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum State {
    Pending,
    Completed,
    Failed,
    Interrupted,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    assignment: Assignment,
    path: PathBuf,
    state: State,
    digest: Option<String>,
    started: u64,
}

type Ledger = BTreeMap<String, Entry>;

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn lock_file(home: &Path, name: &str) -> Result<File, Error> {
    fs::create_dir_all(home.join("locks"))?;
    Ok(File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(home.join("locks").join(name))?)
}

pub fn lock_registry(home: &Path) -> Result<File, Error> {
    let lock = lock_file(home, "registry")?;
    FileExt::lock(&lock)?;
    Ok(lock)
}

fn read(home: &Path) -> Result<Ledger, Error> {
    match fs::read(home.join("ledger.json")) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| Error::Storage),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Ledger::new()),
        Err(e) => Err(e.into()),
    }
}

fn save(home: &Path, ledger: &Ledger) -> Result<(), Error> {
    registry::publish(
        &home.join("ledger.json"),
        &serde_json::to_vec(ledger).map_err(|_| Error::Storage)?,
    )
}

// A pending entry is itself the charge. Never infer death from an expired timestamp.
pub fn recover(home: &Path) -> Result<(), Error> {
    let _guard = lock_registry(home)?;
    let mut ledger = read(home)?;
    let mut changed = false;
    for (id, entry) in &mut ledger {
        if entry.state != State::Pending {
            continue;
        }
        let lock = lock_file(home, id)?;
        match FileExt::try_lock(&lock) {
            Ok(()) => (),
            Err(TryLockError::WouldBlock) => continue,
            Err(_) => return Err(Error::Storage),
        };
        // Renaming is best effort. Registry state alone excludes partial files.
        let _ = fs::rename(&entry.path, entry.path.with_extension("interrupted"));
        entry.state = State::Interrupted;
        changed = true;
    }
    if changed {
        save(home, &ledger)?
    }
    Ok(())
}

pub struct Reservation {
    pub id: String,
    pub started: u64,
    home: PathBuf,
    path: PathBuf,
    _lock: File,
}

pub fn reserve(installed: &Installed) -> Result<Reservation, Error> {
    let home = &installed.home;
    let a = &installed.assignment;
    recover(home)?;
    let _guard = lock_registry(home)?;
    let mut ledger = read(home)?;
    if ledger.values().filter(|r| r.assignment == *a).count() >= installed.policy.max_runs as usize
    {
        return Err(Error::Budget);
    }
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| Error::Storage)?;
    let id = format!("run_{:032x}", u128::from_be_bytes(bytes));
    if ledger.contains_key(&id) {
        return Err(Error::Storage);
    }
    let lock = lock_file(home, &id)?;
    FileExt::lock(&lock)?;
    let path = installed
        .policy
        .evidence
        .directory
        .join(&a.version)
        .join(&id);
    let started = now();
    ledger.insert(
        id.clone(),
        Entry {
            assignment: a.clone(),
            state: State::Pending,
            path: path.clone(),
            digest: None,
            started,
        },
    );
    save(home, &ledger)?;
    Ok(Reservation {
        id,
        home: home.clone(),
        path,
        started,
        _lock: lock,
    })
}

impl Reservation {
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn prepare(&self, installed: &Installed) -> Result<(), Error> {
        fs::create_dir_all(self.path.parent().unwrap())?;
        #[cfg(unix)]
        fs::DirBuilder::new().mode(0o700).create(&self.path)?;
        #[cfg(windows)]
        fs::create_dir(&self.path)?;
        registry::publish(&self.path.join("policy.yaml"), &installed.raw)?;
        registry::publish(&self.path.join("manifest.json"), &installed.manifest)
    }
    pub fn finish(&self, digest: Option<String>, success: bool) -> Result<(), Error> {
        let _guard = lock_registry(&self.home)?;
        let mut ledger = read(&self.home)?;
        let entry = ledger.get_mut(&self.id).ok_or(Error::Storage)?;
        if entry.state != State::Pending || (success && digest.is_none()) {
            return Err(Error::Storage);
        }
        entry.state = if success {
            State::Completed
        } else {
            State::Failed
        };
        entry.digest = digest;
        save(&self.home, &ledger)
    }
}

fn checked(path: &Path, expected: &str, component: &str) -> Result<Vec<u8>, String> {
    let data = fs::read(path).map_err(|_| component.to_owned())?;
    if hash(&data) != expected {
        return Err(component.to_owned());
    }
    Ok(data)
}

// Keep legacy PNG locations. Documents live separately so that input IDs
// such as "record" and "manifest" cannot overwrite evidence metadata.
pub fn input_path(dir: &Path, id: &str, extension: &str) -> Option<PathBuf> {
    if !crate::policy::valid_id(id) {
        return None;
    }
    match extension {
        "png" => Some(dir.join(format!("{id}.png"))),
        "txt" | "json" => Some(dir.join("inputs").join(format!("{id}.{extension}"))),
        _ => None,
    }
}

pub struct Saved {
    pub files: BTreeMap<String, Vec<u8>>,
    pub record: Value,
    pub digest: String,
}

pub fn selection(installed: &Installed, id: &str) -> Result<Saved, Error> {
    let ledger = read(&installed.home)?;
    let entry = ledger.get(id).ok_or(Error::Args)?;
    if entry.assignment != installed.assignment || entry.state != State::Completed {
        return Err(Error::Args);
    }
    let saved = inspect(entry).map_err(|_| Error::Corrupt)?;
    let result = &saved.record["result"];
    if result["operation"] != "evaluate"
        || result["checks"] != "pass"
        || !result["criteria"].is_array()
        || !installed
            .policy
            .inputs
            .iter()
            .all(|i| saved.files.contains_key(&i.id))
    {
        return Err(Error::Args);
    }
    Ok(saved)
}

fn inspect(entry: &Entry) -> Result<Saved, String> {
    let mut files = BTreeMap::new();
    let dir = &entry.path;
    let digest = entry.digest.as_deref().ok_or("state")?;
    let data = checked(&dir.join("record.json"), digest, "record")?;
    let record: Value = serde_json::from_slice(&data).map_err(|_| "record")?;
    checked(
        &dir.join("policy.yaml"),
        &entry.assignment.policy_sha256,
        "policy",
    )?;
    checked(
        &dir.join("manifest.json"),
        &entry.assignment.version,
        "manifest",
    )?;
    if let Some(inputs) = record["inputs"].as_object() {
        for (id, meta) in inputs {
            if let Some(digest) = meta["normalized_sha256"].as_str() {
                let extension = match meta.get("extension") {
                    None => "png",
                    Some(value) => value.as_str().ok_or(id)?,
                };
                let path = input_path(dir, id, extension).ok_or(id)?;
                files.insert(id.clone(), checked(&path, digest, id)?);
            }
        }
    }
    Ok(Saved {
        files,
        record,
        digest: digest.to_owned(),
    })
}

pub fn verify(home: &Path, id: &str, original: Option<&Path>) -> Result<(u8, Value), Error> {
    recover(home)?;
    let ledger = read(home)?;
    let entry = ledger.get(id).ok_or(Error::Args)?;
    let mut mismatches = Vec::new();
    match inspect(entry) {
        Err(component) => mismatches.push(component),
        Ok(saved) => {
            if let Some(sources) = saved.record["sources"].as_object() {
                for (id, digest) in sources {
                    let good = ledger.get(id).is_some_and(|e| {
                        e.state == State::Completed
                            && e.assignment == entry.assignment
                            && e.digest.as_deref() == digest.as_str()
                            && inspect(e).is_ok()
                    });
                    if !good {
                        mismatches.push(format!("source:{id}"))
                    }
                }
            }
        }
    }
    if let Some(path) = original
        && let Err(component) = checked(path, &entry.assignment.policy_sha256, "original_policy")
    {
        mismatches.push(component)
    }
    let valid = mismatches.is_empty();
    let mut result = json!({"schema_version":1,"verified":valid,"run_id":id,"state":entry.state,"mismatches":mismatches});
    if !valid {
        result["error"] = json!({"code":"evidence_integrity_failed","message":"Evidence is missing, incomplete or changed."});
    }
    Ok((if valid { 0 } else { 4 }, result))
}
