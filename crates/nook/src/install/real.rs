//! The real [`System`]: HKCU registry, user PATH and files on this PC through `windows-sys`.
//! Compiled everywhere nook builds, but only the user's own `nook setup` / `nook uninstall`
//! ever runs it. Tests use `FakeSystem`.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::ptr::{null, null_mut};

use anyhow::{Context, Result, bail};
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_EXPAND_SZ, REG_OPTION_NON_VOLATILE,
    REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegEnumValueW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE};

use super::system::{RunOutput, System};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const FONTS_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts";
const ENV_KEY: &str = "Environment";

pub struct RealSystem;

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// An open registry key, closed on drop.
struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the handle came from a successful open/create and is closed once.
        unsafe { RegCloseKey(self.0) };
    }
}

fn open(root: HKEY, key: &str, access: u32) -> Option<Key> {
    let mut h: HKEY = null_mut();
    // SAFETY: `wide` strings are NUL-terminated and outlive the call; `h` is a valid out pointer.
    let rc = unsafe { RegOpenKeyExW(root, wide(key).as_ptr(), 0, access, &mut h) };
    (rc == ERROR_SUCCESS).then_some(Key(h))
}

fn create(key: &str) -> Result<Key> {
    let mut h: HKEY = null_mut();
    // SAFETY: as in `open`; null class/security/disposition are allowed by the API.
    let rc = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            0,
            null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE | KEY_QUERY_VALUE,
            null(),
            &mut h,
            null_mut(),
        )
    };
    if rc != ERROR_SUCCESS {
        bail!("cannot create HKCU\\{key} (error {rc})");
    }
    Ok(Key(h))
}

/// A string value's raw text (no `%VAR%` expansion) and its registry type.
fn query(k: &Key, name: &str) -> Option<(String, u32)> {
    let n = wide(name);
    let (mut ty, mut len) = (0u32, 0u32);
    // SAFETY: first call only asks for type and size.
    let rc = unsafe { RegQueryValueExW(k.0, n.as_ptr(), null(), &mut ty, null_mut(), &mut len) };
    if rc != ERROR_SUCCESS || (ty != REG_SZ && ty != REG_EXPAND_SZ) {
        return None;
    }
    let mut buf = vec![0u16; (len as usize).div_ceil(2) + 1];
    let mut len2 = (buf.len() * 2) as u32;
    // SAFETY: `buf` is at least `len2` bytes.
    let rc = unsafe { RegQueryValueExW(k.0, n.as_ptr(), null(), &mut ty, buf.as_mut_ptr().cast(), &mut len2) };
    if rc != ERROR_SUCCESS {
        return None;
    }
    let chars = (len2 as usize / 2).min(buf.len());
    let end = buf[..chars].iter().position(|&c| c == 0).unwrap_or(chars);
    Some((String::from_utf16_lossy(&buf[..end]), ty))
}

fn put(k: &Key, name: &str, value: &str, ty: u32) -> Result<()> {
    let v = wide(value);
    // SAFETY: `v` is a NUL-terminated UTF-16 buffer; the byte length includes the NUL.
    let rc = unsafe { RegSetValueExW(k.0, wide(name).as_ptr(), 0, ty, v.as_ptr().cast(), (v.len() * 2) as u32) };
    if rc != ERROR_SUCCESS {
        bail!("cannot write registry value `{name}` (error {rc})");
    }
    Ok(())
}

fn value_names(root: HKEY, key: &str) -> Vec<String> {
    let Some(k) = open(root, key, KEY_QUERY_VALUE) else { return Vec::new() };
    let mut out = Vec::new();
    for i in 0.. {
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        // SAFETY: `buf` holds `len` UTF-16 units; data pointers are null (names only).
        let rc = unsafe { RegEnumValueW(k.0, i, buf.as_mut_ptr(), &mut len, null(), null_mut(), null_mut(), null_mut()) };
        if rc != ERROR_SUCCESS {
            break;
        }
        out.push(String::from_utf16_lossy(&buf[..len as usize]));
    }
    out
}

/// Tell running programs (Explorer, new terminals) that the environment changed.
fn broadcast_environment() {
    let mut result = 0usize;
    // SAFETY: `lparam` points at a NUL-terminated "Environment" string that outlives the call.
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            wide(ENV_KEY).as_ptr() as isize,
            SMTO_ABORTIFHUNG,
            5000,
            &mut result,
        );
    }
}

impl System for RealSystem {
    fn set_string(&self, key: &str, name: &str, value: &str) -> Result<()> {
        put(&create(key)?, name, value, REG_SZ)
    }

    fn get_string(&self, key: &str, name: &str) -> Option<String> {
        query(&open(HKEY_CURRENT_USER, key, KEY_QUERY_VALUE)?, name).map(|(v, _)| v)
    }

    fn delete_tree(&self, key: &str) -> Result<()> {
        // SAFETY: NUL-terminated subkey under HKCU.
        let rc = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(key).as_ptr()) };
        // 2 = not found: already gone is fine.
        if rc != ERROR_SUCCESS && rc != 2 {
            bail!("cannot delete HKCU\\{key} (error {rc})");
        }
        Ok(())
    }

    fn key_exists(&self, key: &str) -> bool {
        open(HKEY_CURRENT_USER, key, KEY_QUERY_VALUE).is_some()
    }

    fn get_user_path(&self) -> Option<String> {
        query(&open(HKEY_CURRENT_USER, ENV_KEY, KEY_QUERY_VALUE)?, "Path").map(|(v, _)| v)
    }

    fn set_user_path(&self, value: &str) -> Result<()> {
        // Keep it REG_EXPAND_SZ so entries like %USERPROFILE%\bin keep expanding.
        put(&create(ENV_KEY)?, "Path", value, REG_EXPAND_SZ)?;
        broadcast_environment();
        Ok(())
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        fs::read(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        fs::write(path, bytes).with_context(|| format!("writing {}", path.display()))
    }

    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn copy(&self, from: &Path, to: &Path) -> Result<()> {
        fs::copy(from, to).with_context(|| format!("copying {} to {}", from.display(), to.display()))?;
        Ok(())
    }

    fn remove(&self, path: &Path) -> Result<()> {
        match fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e).with_context(|| format!("removing {}", path.display())),
            _ => Ok(()),
        }
    }

    fn remove_dir_if_empty(&self, path: &Path) {
        let _ = fs::remove_dir(path); // fails (and is ignored) when not empty
    }

    fn home(&self) -> PathBuf {
        dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
    }

    fn local_app_data(&self) -> PathBuf {
        dirs::data_local_dir().unwrap_or_else(|| self.home().join("AppData").join("Local"))
    }

    fn profile_path(&self) -> PathBuf {
        // `dirs` asks the shell for the Documents known folder, so a OneDrive-redirected
        // Documents is found instead of guessed.
        let docs = dirs::document_dir().unwrap_or_else(|| self.home().join("Documents"));
        docs.join("PowerShell").join("Microsoft.PowerShell_profile.ps1")
    }

    fn current_exe(&self) -> PathBuf {
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("nook.exe"));
        let exe = exe.canonicalize().unwrap_or(exe);
        // canonicalize gives a \\?\ prefix on Windows; strip it.
        match exe.to_string_lossy().strip_prefix(r"\\?\") {
            Some(rest) => PathBuf::from(rest),
            None => exe,
        }
    }

    fn run(&self, cmd: &str, args: &[&str]) -> Result<RunOutput> {
        let program = self.which(cmd).unwrap_or_else(|| PathBuf::from(cmd));
        let is_script = program
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
        let mut c = if is_script {
            let mut c = Command::new("cmd");
            c.arg("/C").arg(&program);
            c
        } else {
            Command::new(&program)
        };
        c.args(args).stdin(Stdio::null()).creation_flags(CREATE_NO_WINDOW);
        let out = c.output().with_context(|| format!("cannot run `{cmd}`"))?;
        Ok(RunOutput {
            status: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        })
    }

    fn which(&self, name: &str) -> Option<PathBuf> {
        let exts: Vec<String> = std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into())
            .split(';')
            .filter(|e| !e.is_empty())
            .map(str::to_string)
            .collect();
        let has_ext = Path::new(name).extension().is_some();
        for dir in std::env::split_paths(&std::env::var_os("PATH")?) {
            if has_ext && dir.join(name).is_file() {
                return Some(dir.join(name));
            }
            for e in &exts {
                let p = dir.join(format!("{name}{e}"));
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        None
    }

    fn installed_fonts(&self) -> Vec<String> {
        let mut v = value_names(HKEY_CURRENT_USER, FONTS_KEY); // per-user fonts
        v.extend(value_names(HKEY_LOCAL_MACHINE, FONTS_KEY));
        v
    }
}
