//! Step 4: Explorer "Open with nook" (PLAN 8.11 v1): two HKCU keys, no admin rights. On
//! Windows 11 they show under "Show more options".

use anyhow::Result;

use super::{Status, Step, StepId};
use crate::install::record::{Entry, Kind, Record};
use crate::install::system::System;

pub struct Explorer;

/// Right-click a folder, and right-click empty space inside a folder.
pub const KEYS: [&str; 2] = [r"Software\Classes\Directory\shell\nook", r"Software\Classes\Directory\Background\shell\nook"];
const LABEL: &str = "Open with nook";

/// The `command` value: Windows Terminal when present, else PowerShell 7 in the same window.
pub fn command_line(sys: &dyn System) -> String {
    let exe = sys.current_exe().to_string_lossy().into_owned();
    if sys.which("wt.exe").is_some() {
        format!("wt.exe -d \"%V\" \"{exe}\" .")
    } else {
        format!("pwsh -NoExit -Command \"& '{exe}' .\"")
    }
}

fn icon(sys: &dyn System) -> String {
    format!("\"{}\",0", sys.current_exe().to_string_lossy())
}

/// (key, value name, value) for everything the step writes.
fn values(sys: &dyn System) -> Vec<(String, &'static str, String)> {
    let mut v = Vec::new();
    for k in KEYS {
        v.push((k.to_string(), "", LABEL.to_string()));
        v.push((k.to_string(), "Icon", icon(sys)));
        v.push((format!(r"{k}\command"), "", command_line(sys)));
    }
    v
}

impl Step for Explorer {
    fn id(&self) -> StepId {
        StepId::Explorer
    }

    fn title(&self) -> &'static str {
        "Explorer menu"
    }

    fn check(&self, sys: &dyn System) -> Status {
        let vals = values(sys);
        let right = vals.iter().filter(|(k, n, v)| sys.get_string(k, n).as_deref() == Some(v.as_str())).count();
        match right {
            n if n == vals.len() => Status::Done,
            0 if !KEYS.iter().any(|k| sys.key_exists(k)) => Status::Todo,
            _ => Status::Partial("the menu keys exist but differ (exe moved?)".into()),
        }
    }

    fn plan(&self, sys: &dyn System) -> Vec<String> {
        let cmd = command_line(sys);
        let mut v = Vec::new();
        for k in KEYS {
            v.push(format!("add HKCU\\{k}  (Default) = {LABEL}"));
            v.push(format!("add HKCU\\{k}  Icon = {}", icon(sys)));
            v.push(format!("add HKCU\\{k}\\command  (Default) = {cmd}"));
        }
        if sys.which("wt.exe").is_none() {
            v.push("Windows Terminal (wt.exe) not found: the menu opens nook in PowerShell instead".into());
        }
        v
    }

    fn apply(&self, sys: &dyn System, rec: &mut Record) -> Result<Vec<String>> {
        if self.check(sys) == Status::Done {
            return Ok(Vec::new());
        }
        for (k, n, v) in values(sys) {
            sys.set_string(&k, n, &v)?;
        }
        for k in KEYS {
            rec.push(Entry::new("explorer", Kind::RegKey, k));
        }
        Ok(vec!["Explorer: \"Open with nook\" added (Windows 11: under \"Show more options\")".into()])
    }
}
