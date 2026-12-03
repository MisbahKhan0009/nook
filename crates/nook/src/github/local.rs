//! Which repos are already on this PC: a folder whose `origin` remote matches the repo URL.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::repos::Repo;

/// Reduce a remote URL (https, ssh, scp-like, with or without `.git`) to lowercase
/// `owner/name` for github.com; None for other hosts or odd shapes.
pub fn normalize(url: &str) -> Option<String> {
    let u = url.trim();
    let path = if let Some(rest) = u.strip_prefix("git@") {
        let (host, path) = rest.split_once(':')?;
        host.eq_ignore_ascii_case("github.com").then_some(path)?
    } else {
        let rest = u.split_once("://")?.1;
        let (auth_host, path) = rest.split_once('/')?;
        let host = auth_host.rsplit('@').next()?.split(':').next()?;
        host.eq_ignore_ascii_case("github.com").then_some(path)?
    };
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let mut parts = path.split('/');
    let (owner, name) = (parts.next()?, parts.next()?);
    if parts.next().is_some() || owner.is_empty() || name.is_empty() {
        return None;
    }
    Some(format!("{owner}/{name}").to_lowercase())
}

/// `origin` URL of the git repo at `dir`, if it has one.
pub(crate) fn origin_url(dir: &Path) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(dir).args(["remote", "get-url", "origin"]);
    cmd.env("GIT_TERMINAL_PROMPT", "0").stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The first candidate folder whose `origin` is this repo.
pub fn is_local(repo: &Repo, candidates: &[PathBuf]) -> Option<PathBuf> {
    let want = normalize(&repo.url).unwrap_or_else(|| format!("{}/{}", repo.owner, repo.name).to_lowercase());
    candidates.iter().find(|c| origin_url(c).and_then(|u| normalize(&u)).as_deref() == Some(want.as_str())).cloned()
}

/// Recent workspaces plus the immediate subfolders of `clone_dir` that contain `.git`.
pub fn candidates(recent_paths: &[PathBuf], clone_dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut push = |p: PathBuf| {
        if !out.contains(&p) {
            out.push(p);
        }
    };
    for p in recent_paths {
        push(p.clone());
    }
    if let Ok(rd) = std::fs::read_dir(clone_dir) {
        let mut subs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.join(".git").exists()).collect();
        subs.sort();
        subs.into_iter().for_each(push);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(url: &str) -> Repo {
        Repo {
            owner: "Alice".into(),
            name: "Tool".into(),
            description: String::new(),
            language: None,
            private: false,
            updated_at: String::new(),
            default_branch: None,
            url: url.into(),
        }
    }

    fn git_repo(dir: &Path, remote: Option<&str>) {
        std::fs::create_dir_all(dir).unwrap();
        let git = |args: &[&str]| {
            let ok = Command::new("git").arg("-C").arg(dir).args(args).output().unwrap().status.success();
            assert!(ok, "git {args:?}");
        };
        git(&["init", "-q"]);
        if let Some(r) = remote {
            git(&["remote", "add", "origin", r]);
        }
    }

    #[test]
    fn normalize_forms() {
        let want = Some("alice/tool".to_string());
        for u in [
            "https://github.com/Alice/Tool",
            "https://github.com/alice/tool.git",
            "https://user@github.com/alice/tool.git/",
            "git@github.com:Alice/Tool.git",
            "ssh://git@github.com/alice/tool.git",
            "ssh://git@github.com:22/alice/tool",
            "HTTPS://GitHub.com/alice/tool\n",
        ] {
            assert_eq!(normalize(u), want, "{u}");
        }
        assert_eq!(normalize("https://gitlab.com/alice/tool"), None);
        assert_eq!(normalize("https://github.com/alice"), None);
        assert_eq!(normalize("https://github.com/alice/tool/extra"), None);
        assert_eq!(normalize("/some/local/path"), None);
    }

    #[test]
    fn is_local_matches_origin() {
        let tmp = tempfile::tempdir().unwrap();
        let (a, b, c) = (tmp.path().join("a"), tmp.path().join("b"), tmp.path().join("c"));
        git_repo(&a, Some("https://github.com/other/thing.git"));
        git_repo(&b, Some("git@github.com:alice/tool.git"));
        git_repo(&c, None);
        let missing = tmp.path().join("missing");
        let found = is_local(&repo("https://github.com/Alice/Tool"), &[missing, c, a.clone(), b.clone()]);
        assert_eq!(found, Some(b));
        assert_eq!(is_local(&repo("https://github.com/alice/nope"), &[a]), None);
    }

    #[test]
    fn candidates_merge_recent_and_clone_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let clone = tmp.path().join("projects");
        git_repo(&clone.join("one"), None);
        git_repo(&clone.join("two"), None);
        std::fs::create_dir_all(clone.join("plain")).unwrap();
        let recent = vec![clone.join("two"), tmp.path().join("elsewhere")];
        let got = candidates(&recent, &clone);
        assert_eq!(got, [clone.join("two"), tmp.path().join("elsewhere"), clone.join("one")]);
        assert_eq!(candidates(&[], &tmp.path().join("nope")), Vec::<PathBuf>::new());
    }
}
