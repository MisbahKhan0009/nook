//! Command line: `nook [PATH] [--cmd "<program and args>"|none] [--shot PNG --shot-after SECS]
//! [--exit-after SECS]`.

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub struct Args {
    /// Working directory of the pane, absolute.
    pub path: PathBuf,
    /// Program and args, or `None` for no pane (`--cmd none`).
    pub cmd: Option<Vec<String>>,
    pub shot: Option<PathBuf>,
    pub shot_after: f64,
    pub exit_after: Option<f64>,
    /// Dev flag: render this many frames of the current screen after `--shot-after`, print timings.
    pub bench_frames: Option<u32>,
}

impl Args {
    pub fn folder_name(&self) -> String {
        self.path.file_name().map_or_else(|| self.path.display().to_string(), |n| n.to_string_lossy().into_owned())
    }
}

pub fn parse(args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut out = Args {
        path: PathBuf::new(),
        cmd: Some(vec!["claude".to_string()]),
        shot: None,
        shot_after: 5.0,
        exit_after: None,
        bench_frames: None,
    };
    let mut path: Option<PathBuf> = None;
    let mut it = args;
    let secs = |name: &str, v: Option<String>| -> Result<f64, String> {
        v.ok_or(format!("{name} needs a number"))?.parse::<f64>().ok().filter(|s| *s >= 0.0).ok_or(format!("{name} needs a number of seconds"))
    };
    while let Some(a) = it.next() {
        match a.as_str() {
            "--cmd" => {
                let v = it.next().ok_or("--cmd needs a value")?;
                out.cmd = if v.trim().eq_ignore_ascii_case("none") { None } else { Some(split_cmd(&v)) };
                if out.cmd.as_ref().is_some_and(Vec::is_empty) {
                    return Err("--cmd is empty".into());
                }
            }
            "--shot" => out.shot = Some(PathBuf::from(it.next().ok_or("--shot needs a path")?)),
            "--shot-after" => out.shot_after = secs("--shot-after", it.next())?,
            "--bench-frames" => {
                out.bench_frames = Some(it.next().and_then(|v| v.parse().ok()).ok_or("--bench-frames needs a count")?)
            }
            "--exit-after" => out.exit_after = Some(secs("--exit-after", it.next())?),
            s if s.starts_with("--") => return Err(format!("unknown option {s}")),
            _ if path.is_none() => path = Some(PathBuf::from(a)),
            _ => return Err("only one PATH is allowed".into()),
        }
    }
    let p = path.unwrap_or_else(|| PathBuf::from("."));
    out.path = std::path::absolute(&p).unwrap_or(p);
    Ok(out)
}

/// Split on spaces; double quotes group words.
pub fn split_cmd(s: &str) -> Vec<String> {
    let (mut out, mut cur, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
    for ch in s.chars() {
        match ch {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => {
                cur.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(v: &[&str]) -> Result<Args, String> {
        parse(v.iter().map(|s| s.to_string()))
    }

    #[test]
    fn defaults_run_claude_in_cwd() {
        let a = p(&[]).unwrap();
        assert_eq!(a.cmd, Some(vec!["claude".to_string()]));
        assert!(a.path.is_absolute());
        assert!(a.shot.is_none() && a.exit_after.is_none());
    }

    #[test]
    fn options_parse() {
        let a = p(&["--cmd", "pwsh -NoLogo", "--shot", "a.png", "--shot-after", "2.5", "--exit-after", "40", "."]).unwrap();
        assert_eq!(a.cmd, Some(vec!["pwsh".to_string(), "-NoLogo".to_string()]));
        assert_eq!((a.shot_after, a.exit_after), (2.5, Some(40.0)));
        assert_eq!(p(&["--cmd", "NONE"]).unwrap().cmd, None);
    }

    #[test]
    fn bad_input_is_rejected() {
        assert!(p(&["--bogus"]).is_err());
        assert!(p(&["--exit-after", "x"]).is_err());
        assert!(p(&["a", "b"]).is_err());
    }

    #[test]
    fn quotes_group_words() {
        assert_eq!(split_cmd(r#"a "b c" d"#), vec!["a", "b c", "d"]);
        assert!(split_cmd("   ").is_empty());
    }
}
