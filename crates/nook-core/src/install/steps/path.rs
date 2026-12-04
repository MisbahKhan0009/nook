//! Step 5: PATH. Adds the folder of the running `nook.exe` to the user `Path`
//! (HKCU\Environment); `System::set_user_path` broadcasts `WM_SETTINGCHANGE`.

use anyhow::Result;

use super::{Status, Step, StepId};
use crate::install::record::{Entry, Kind, Record};
use crate::install::system::System;

pub struct PathStep;

/// The folder to add: where this exe lives, without a trailing backslash.
pub fn exe_dir(sys: &dyn System) -> String {
    let dir = sys.current_exe().parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    dir.trim_end_matches(['\\', '/']).to_string()
}

/// Exact entry match, ignoring case and a trailing backslash.
fn same(a: &str, b: &str) -> bool {
    a.trim().trim_end_matches(['\\', '/']).eq_ignore_ascii_case(b.trim().trim_end_matches(['\\', '/']))
}

pub fn contains(path: &str, entry: &str) -> bool {
    path.split(';').any(|p| same(p, entry))
}

/// `path` without any entry equal to `entry`; the other entries are untouched.
pub fn without(path: &str, entry: &str) -> String {
    path.split(';').filter(|p| !same(p, entry)).collect::<Vec<_>>().join(";")
}

impl Step for PathStep {
    fn id(&self) -> StepId {
        StepId::Path
    }

    fn title(&self) -> &'static str {
        "PATH"
    }

    fn check(&self, sys: &dyn System) -> Status {
        match sys.get_user_path() {
            Some(p) if contains(&p, &exe_dir(sys)) => Status::Done,
            _ => Status::Todo,
        }
    }

    fn plan(&self, sys: &dyn System) -> Vec<String> {
        let dir = exe_dir(sys);
        match self.check(sys) {
            Status::Done => vec![format!("{dir} is already on your user PATH")],
            _ => vec![format!("add {dir} to your user PATH (HKCU\\Environment\\Path), then tell running programs")],
        }
    }

    fn apply(&self, sys: &dyn System, rec: &mut Record) -> Result<Vec<String>> {
        let dir = exe_dir(sys);
        let current = sys.get_user_path().unwrap_or_default();
        if contains(&current, &dir) {
            return Ok(Vec::new());
        }
        let new = if current.is_empty() {
            dir.clone()
        } else if current.ends_with(';') {
            format!("{current}{dir};") // keep the trailing ';' so undo restores it exactly
        } else {
            format!("{current};{dir}")
        };
        sys.set_user_path(&new)?;
        rec.push(Entry::new("path", Kind::PathEntry, &dir));
        Ok(vec![format!("PATH: added {dir} (open a new terminal to use `nook`)")])
    }
}
