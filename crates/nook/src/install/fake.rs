//! In-memory [`System`] for tests: registry, user PATH and files live in maps, commands
//! are scripted, and every mutating call is logged so a test can prove a dry run wrote nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Result, bail};

use super::system::{RunOutput, System};

#[derive(Default)]
struct State {
    reg: BTreeMap<String, BTreeMap<String, String>>,
    path: Option<String>,
    files: BTreeMap<PathBuf, Vec<u8>>,
    rules: Vec<(String, RunOutput)>,
    which: BTreeSet<String>,
    fonts: Vec<String>,
    log: Vec<String>,
}

pub struct FakeSystem {
    home: PathBuf,
    local: PathBuf,
    profile: PathBuf,
    exe: PathBuf,
    state: Mutex<State>,
}

/// Registry keys compare case-insensitively, like Windows.
fn norm(key: &str) -> String {
    key.trim_matches('\\').to_lowercase()
}

impl FakeSystem {
    /// A fake machine with `home` as the user profile folder (a temp dir when the code
    /// under test also uses the real file system, as the Claude settings merge does).
    pub fn new(home: &Path) -> Self {
        FakeSystem {
            home: home.to_path_buf(),
            local: home.join("AppData").join("Local"),
            profile: home.join("Documents").join("PowerShell").join("Microsoft.PowerShell_profile.ps1"),
            exe: home.join("bin").join("nook.exe"),
            state: Mutex::new(State::default()),
        }
    }

    /// Script a command: the first rule whose `cmd args` text starts with `prefix` answers.
    /// Unscripted commands fail to start, like a program that is not installed.
    pub fn script(self, prefix: &str, status: i32, stdout: &str) -> Self {
        let out = RunOutput { status, stdout: stdout.into(), stderr: String::new() };
        self.state.lock().unwrap().rules.push((prefix.into(), out));
        self
    }

    pub fn with_which(self, name: &str) -> Self {
        self.state.lock().unwrap().which.insert(name.to_lowercase());
        self
    }

    pub fn with_font(self, value_name: &str) -> Self {
        self.state.lock().unwrap().fonts.push(value_name.into());
        self
    }

    pub fn with_path(self, value: &str) -> Self {
        self.state.lock().unwrap().path = Some(value.into());
        self
    }

    pub fn with_file(self, path: &Path, bytes: &[u8]) -> Self {
        self.state.lock().unwrap().files.insert(path.to_path_buf(), bytes.to_vec());
        self
    }

    pub fn with_reg(self, key: &str, name: &str, value: &str) -> Self {
        self.set_string(key, name, value).unwrap();
        self.state.lock().unwrap().log.clear();
        self
    }

    /// Everything that changed the machine or ran a command, in order.
    pub fn log(&self) -> Vec<String> {
        self.state.lock().unwrap().log.clone()
    }

    /// The log without command runs: only real writes.
    pub fn writes(&self) -> Vec<String> {
        self.log().into_iter().filter(|l| !l.starts_with("run ")).collect()
    }

    pub fn clear_log(&self) {
        self.state.lock().unwrap().log.clear();
    }

    /// A comparable picture of registry, PATH and files (not the log).
    pub fn snapshot(&self) -> String {
        let s = self.state.lock().unwrap();
        format!("{:?}\n{:?}\n{:?}", s.reg, s.path, s.files)
    }

    pub fn file(&self, path: &Path) -> Option<Vec<u8>> {
        self.state.lock().unwrap().files.get(path).cloned()
    }

    pub fn file_paths(&self) -> Vec<PathBuf> {
        self.state.lock().unwrap().files.keys().cloned().collect()
    }
}

impl System for FakeSystem {
    fn set_string(&self, key: &str, name: &str, value: &str) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        s.log.push(format!("reg set {key} [{name}] = {value}"));
        s.reg.entry(norm(key)).or_default().insert(name.to_lowercase(), value.to_string());
        Ok(())
    }

    fn get_string(&self, key: &str, name: &str) -> Option<String> {
        self.state.lock().unwrap().reg.get(&norm(key))?.get(&name.to_lowercase()).cloned()
    }

    fn delete_tree(&self, key: &str) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        s.log.push(format!("reg delete {key}"));
        let k = norm(key);
        let sub = format!("{k}\\");
        s.reg.retain(|name, _| *name != k && !name.starts_with(&sub));
        Ok(())
    }

    fn key_exists(&self, key: &str) -> bool {
        let k = norm(key);
        let sub = format!("{k}\\");
        self.state.lock().unwrap().reg.keys().any(|n| *n == k || n.starts_with(&sub))
    }

    fn get_user_path(&self) -> Option<String> {
        self.state.lock().unwrap().path.clone()
    }

    fn set_user_path(&self, value: &str) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        s.log.push(format!("set user path = {value}"));
        s.path = Some(value.to_string());
        Ok(())
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let s = self.state.lock().unwrap();
        s.files.get(path).cloned().ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        s.log.push(format!("write {}", path.display()));
        s.files.insert(path.to_path_buf(), bytes.to_vec());
        Ok(())
    }

    fn exists(&self, path: &Path) -> bool {
        self.state.lock().unwrap().files.contains_key(path)
    }

    fn copy(&self, from: &Path, to: &Path) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        s.log.push(format!("copy {} -> {}", from.display(), to.display()));
        let Some(bytes) = s.files.get(from).cloned() else { bail!("copy: {} is missing", from.display()) };
        s.files.insert(to.to_path_buf(), bytes);
        Ok(())
    }

    fn remove(&self, path: &Path) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        s.log.push(format!("remove {}", path.display()));
        s.files.remove(path);
        Ok(())
    }

    fn remove_dir_if_empty(&self, path: &Path) {
        self.state.lock().unwrap().log.push(format!("remove dir {}", path.display()));
    }

    fn home(&self) -> PathBuf {
        self.home.clone()
    }

    fn local_app_data(&self) -> PathBuf {
        self.local.clone()
    }

    fn profile_path(&self) -> PathBuf {
        self.profile.clone()
    }

    fn current_exe(&self) -> PathBuf {
        self.exe.clone()
    }

    fn run(&self, cmd: &str, args: &[&str]) -> Result<RunOutput> {
        let mut s = self.state.lock().unwrap();
        let line = std::iter::once(cmd).chain(args.iter().copied()).collect::<Vec<_>>().join(" ");
        s.log.push(format!("run {line}"));
        match s.rules.iter().find(|(p, _)| line.starts_with(p.as_str())) {
            Some((_, out)) => Ok(out.clone()),
            None => bail!("fake: `{cmd}` is not installed"),
        }
    }

    fn which(&self, name: &str) -> Option<PathBuf> {
        let n = name.to_lowercase();
        let n = n.strip_suffix(".exe").unwrap_or(&n);
        self.state.lock().unwrap().which.contains(n).then(|| PathBuf::from(format!("C:\\fake\\{n}.exe")))
    }

    fn installed_fonts(&self) -> Vec<String> {
        self.state.lock().unwrap().fonts.clone()
    }
}
