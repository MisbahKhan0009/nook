//! Argument builders for `gh repo create`, `gh repo clone` and `gh auth login`.
//! Run create/clone with `gh::run_streaming`, cwd = the clone directory.

use std::path::Path;

/// The create-repo form.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CreateForm {
    pub owner: String,
    pub name: String,
    pub description: String,
    pub private: bool,
    pub readme: bool,
    pub gitignore: Option<String>,
    pub license: Option<String>,
}

/// GitHub repo-name rules: 1-100 chars of `[A-Za-z0-9._-]`, not `.` or `..`, no `.git` suffix.
pub fn validate_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("Name is required".into());
    }
    if name.chars().count() > 100 {
        return Err("Name is too long (max 100)".into());
    }
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')) {
        return Err("Use letters, digits, '.', '-' and '_' only".into());
    }
    if name == "." || name == ".." {
        return Err("Name cannot be '.' or '..'".into());
    }
    if name.to_ascii_lowercase().ends_with(".git") {
        return Err("Name cannot end with '.git'".into());
    }
    Ok(())
}

/// `repo create <owner>/<name> --private|--public … --clone`; run with cwd = clone dir.
pub fn create_args(form: &CreateForm) -> Vec<String> {
    let mut a: Vec<String> = vec!["repo".into(), "create".into(), format!("{}/{}", form.owner, form.name)];
    a.push(if form.private { "--private" } else { "--public" }.into());
    let desc = form.description.trim();
    if !desc.is_empty() {
        a.extend(["--description".into(), desc.to_string()]);
    }
    if form.readme {
        a.push("--add-readme".into());
    }
    if let Some(g) = form.gitignore.as_deref().filter(|g| !g.is_empty()) {
        a.extend(["--gitignore".into(), g.to_string()]);
    }
    if let Some(l) = form.license.as_deref().filter(|l| !l.is_empty()) {
        a.extend(["--license".into(), l.to_string()]);
    }
    a.push("--clone".into());
    a
}

/// `repo clone <owner>/<name> <dest>`.
pub fn clone_args(owner: &str, name: &str, dest: &Path) -> Vec<String> {
    vec!["repo".into(), "clone".into(), format!("{owner}/{name}"), dest.to_string_lossy().into_owned()]
}

/// `auth login …` for adding an account; run it in a PTY.
pub fn login_args() -> Vec<String> {
    ["auth", "login", "--hostname", "github.com", "--git-protocol", "https", "--web", "--scopes", "repo,read:org,workflow"]
        .map(String::from)
        .to_vec()
}

/// The one-time code from `! First copy your one-time code: ABCD-1234`.
pub fn parse_device_code(line: &str) -> Option<String> {
    let rest = line.split_once("one-time code:")?.1;
    let code = rest.split_whitespace().next()?;
    let (a, b) = code.split_once('-')?;
    let ok = |s: &str| s.len() == 4 && s.chars().all(|c| c.is_ascii_alphanumeric());
    (ok(a) && ok(b)).then(|| code.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn names() {
        for ok in ["a", "my-repo", "a.b_c-1", ".github", "x.gitx", &"a".repeat(100)] {
            assert_eq!(validate_name(ok), Ok(()), "{ok}");
        }
        for bad in ["", ".", "..", "has space", "a/b", "repo.git", "Repo.GIT", "naïve", &"a".repeat(101)] {
            assert!(validate_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn create_minimal_and_full() {
        let mut f = CreateForm { owner: "acme".into(), name: "x".into(), private: true, ..Default::default() };
        assert_eq!(create_args(&f), ["repo", "create", "acme/x", "--private", "--clone"]);
        f.private = false;
        f.description = " A thing ".into();
        f.readme = true;
        f.gitignore = Some("Rust".into());
        f.license = Some("mit".into());
        assert_eq!(
            create_args(&f),
            [
                "repo", "create", "acme/x", "--public", "--description", "A thing", "--add-readme",
                "--gitignore", "Rust", "--license", "mit", "--clone"
            ]
        );
        f.gitignore = Some(String::new());
        assert!(!create_args(&f).contains(&"--gitignore".to_string()));
    }

    #[test]
    fn clone_and_login() {
        let dest = PathBuf::from("C:/p").join("tool");
        let a = clone_args("alice", "tool", &dest);
        assert_eq!(&a[..3], ["repo", "clone", "alice/tool"]);
        assert!(a[3].ends_with("tool"));
        let l = login_args();
        assert_eq!(&l[..2], ["auth", "login"]);
        assert!(l.contains(&"--web".to_string()) && l.contains(&"repo,read:org,workflow".to_string()));
    }

    #[test]
    fn device_code() {
        let p = parse_device_code;
        assert_eq!(p("! First copy your one-time code: ABCD-1234"), Some("ABCD-1234".into()));
        assert_eq!(p("  ! First copy your one-time code: 1A2B-9Z8Y  "), Some("1A2B-9Z8Y".into()));
        assert_eq!(p("Press Enter to open github.com in your browser..."), None);
        assert_eq!(p("one-time code: nope"), None);
    }
}
