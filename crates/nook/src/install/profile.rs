//! The marked block nook adds to the PowerShell `$PROFILE`, and its exact removal.
//! Everything outside the markers stays byte-identical, line endings included.

pub const START: &str = "# >>> nook >>>";
pub const END: &str = "# <<< nook <<<";

pub fn has_block(text: &str) -> bool {
    text.lines().any(|l| l.trim_end() == START) && text.lines().any(|l| l.trim_end() == END)
}

/// A string safe inside PowerShell double quotes.
fn ps_quote(s: &str) -> String {
    s.replace('`', "``").replace('"', "`\"").replace('$', "`$")
}

/// The block's lines, without line endings.
pub fn block_lines(starship_config: &str) -> Vec<String> {
    vec![
        START.to_string(),
        format!("$env:STARSHIP_CONFIG = \"{}\"", ps_quote(starship_config)),
        "Invoke-Expression (&starship init powershell)".to_string(),
        END.to_string(),
    ]
}

/// The line ending to write: the file's own (CRLF when it has any, or when it is new).
fn eol_of(text: &str) -> &'static str {
    if text.is_empty() || text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// `text` with the block appended, and whether a line break had to be added before it
/// (the file did not end with one). That flag lets [`remove_block`] undo it exactly.
pub fn add_block(text: &str, starship_config: &str) -> (String, bool) {
    let eol = eol_of(text);
    let lead = !text.is_empty() && !text.ends_with('\n');
    let mut out = String::from(text);
    if lead {
        out.push_str(eol);
    }
    for l in block_lines(starship_config) {
        out.push_str(&l);
        out.push_str(eol);
    }
    (out, lead)
}

/// `text` without the block (and, when `lead`, without the line break added before it).
/// `None` when there is no block.
pub fn remove_block(text: &str, lead: bool) -> Option<String> {
    let mut pos = 0;
    let (mut start, mut end) = (None, None);
    for line in text.split_inclusive('\n') {
        let t = line.trim_end();
        if start.is_none() && t == START {
            start = Some(pos);
        } else if start.is_some() && t == END {
            end = Some(pos + line.len());
            break;
        }
        pos += line.len();
    }
    let (s, e) = (start?, end?);
    let mut head = &text[..s];
    if lead {
        head = head.strip_suffix("\r\n").or_else(|| head.strip_suffix('\n')).unwrap_or(head);
    }
    Some(format!("{head}{}", &text[e..]))
}
