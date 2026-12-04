//! Native Windows toast via a hidden PowerShell, with nothing registered on the system.
//!
//! The toast is shown under PowerShell's own app id, so clicking it does NOT focus Windows
//! Terminal (there is no registered nook app id). The in-app toast is the designed one.

use super::Note;

/// PowerShell's own AUMID; lets a toast show without registering anything.
const AUMID: &str = r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe";

/// XML-escape a value. Non-ASCII becomes a numeric character reference so the script is pure
/// ASCII (the stdin code page cannot mangle it, and smart quotes cannot break the PS string).
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_ascii() && !c.is_ascii_control() => out.push(c),
            c if c.is_ascii() => out.push(' '),
            c => out.push_str(&format!("&#{};", c as u32)),
        }
    }
    out
}

/// The PowerShell script that raises the toast for `note`.
pub fn toast_script(note: &Note) -> String {
    let head = format!("\u{25C6} nook \u{00B7} {}", note.project);
    let xml = format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text><text>{}</text></binding></visual></toast>",
        esc(&head),
        esc(&note.title),
        esc(&note.body)
    );
    // The XML sits in a PowerShell single-quoted string: double any `'` (esc already turned
    // them into `&apos;`, so this is belt and braces).
    let xml = xml.replace('\'', "''");
    format!(
        "$ErrorActionPreference = 'Stop'\n\
         [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null\n\
         [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null\n\
         $xml = New-Object Windows.Data.Xml.Dom.XmlDocument\n\
         $xml.LoadXml('{xml}')\n\
         $toast = New-Object Windows.UI.Notifications.ToastNotification $xml\n\
         [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{AUMID}').Show($toast)\n"
    )
}

/// Raise a toast without waiting for it. Errors after spawn are ignored.
#[cfg(windows)]
pub fn show_native(note: &Note) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = toast_script(note);
    let mut child = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            "-",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    let stdin = child.stdin.take();
    std::thread::spawn(move || {
        if let Some(mut stdin) = stdin {
            let _ = stdin.write_all(script.as_bytes());
        }
        // Reading stderr to the end also waits for the child.
        match child.wait_with_output() {
            Ok(out) if !out.status.success() || !out.stderr.is_empty() => {
                log_failure(&format!("exit {:?}: {}", out.status.code(), String::from_utf8_lossy(&out.stderr)));
            }
            Ok(_) => {}
            Err(e) => log_failure(&format!("wait failed: {e}")),
        }
    });
    Ok(())
}

/// Append one line to `~/.nook/notify.log` so a toast that never showed can be diagnosed.
pub fn log_failure(msg: &str) {
    use std::io::Write;
    let flat: String = msg.split_whitespace().collect::<Vec<_>>().join(" ");
    let flat: String = flat.chars().take(500).collect();
    let line = format!("{} native toast failed: {flat}\n", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
    let path = crate::paths::nook_dir().join("notify.log");
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(line.as_bytes());
    }
}

/// Non-Windows: nothing to show.
#[cfg(not(windows))]
pub fn show_native(_note: &Note) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{Kind, Note};
    use super::*;

    fn note(project: &str, title: &str, body: &str) -> Note {
        Note {
            kind: Kind::Finished,
            project: project.into(),
            title: title.into(),
            body: body.into(),
            at_ms: 0,
        }
    }

    #[test]
    fn escapes_special_chars() {
        let s = toast_script(&note("p", "t", "a<b>&'\"c"));
        assert!(s.contains("a&lt;b&gt;&amp;&apos;&quot;c"));
        assert!(!s.contains("a<b"));
    }

    #[test]
    fn newlines_flattened() {
        let s = toast_script(&note("p", "t", "one\ntwo\r\nthree"));
        assert!(s.contains("one two  three"));
    }

    #[test]
    fn unicode_is_ascii_refs() {
        let s = toast_script(&note("p", "t", "caf\u{e9} \u{1F600}"));
        assert!(s.is_ascii());
        assert!(s.contains("caf&#233; &#128512;"));
        assert!(s.contains("&#9670; nook &#183; p"));
    }

    #[test]
    fn script_has_aumid_and_loads() {
        let s = toast_script(&note("p", "t", "b"));
        assert!(s.contains("CreateToastNotifier('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}"));
        assert!(s.contains("ContentType = WindowsRuntime"));
    }

    #[test]
    fn quote_cannot_break_ps_string() {
        let s = toast_script(&note("it's", "t", "x'; Remove-Item *; '"));
        let line = s.lines().find(|l| l.contains("LoadXml")).unwrap();
        // Only the two delimiting quotes remain inside LoadXml('...').
        assert_eq!(line.matches('\'').count(), 2);
    }

    /// Raises a real toast. Run by hand: `cargo test -p nook manual_toast -- --ignored`.
    #[test]
    #[ignore]
    fn manual_toast() {
        show_native(&note("nook", "Claude finished", "Manual toast test.")).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
}
