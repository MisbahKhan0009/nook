//! Fonts come from the Windows font folders, nothing is embedded in the exe.
//! Interface: Segoe UI. Terminal: JetBrains Mono, else Cascadia Mono, else Consolas. Segoe UI
//! Symbol is the fallback of every family for glyphs like the diamond and the circle.

use std::path::PathBuf;
use std::sync::Arc;

use egui::{Context, FontData, FontDefinitions, FontFamily};

pub const MONO_BOLD: &str = "mono-bold";
pub const MONO_ITALIC: &str = "mono-italic";

fn font_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let windir = std::env::var_os("WINDIR").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    dirs.push(windir.join("Fonts"));
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(PathBuf::from(local).join("Microsoft").join("Windows").join("Fonts"));
    }
    dirs
}

/// Lowercase file names of every `.ttf` in `dirs`, with their paths.
fn list(dirs: &[PathBuf]) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(d) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_lowercase();
            if name.ends_with(".ttf") {
                out.push((name, e.path()));
            }
        }
    }
    out
}

fn exact(files: &[(String, PathBuf)], name: &str) -> Option<PathBuf> {
    files.iter().find(|(n, _)| n == name).map(|(_, p)| p.clone())
}

/// The mono fonts found: regular, bold, italic.
#[derive(Debug, Default, PartialEq)]
pub struct Mono {
    pub name: &'static str,
    pub regular: Option<PathBuf>,
    pub bold: Option<PathBuf>,
    pub italic: Option<PathBuf>,
}

fn pick_mono(files: &[(String, PathBuf)]) -> Mono {
    // JetBrains Mono: any installed variant, the plain Regular first.
    let jb = |pred: &dyn Fn(&str) -> bool| {
        files.iter().filter(|(n, _)| n.starts_with("jetbrainsmono") && !n.contains("nl-") && pred(n)).map(|(_, p)| p.clone()).min()
    };
    if let Some(regular) = jb(&|n| n.contains("regular") && !n.contains("italic")) {
        return Mono {
            name: "JetBrains Mono",
            regular: Some(regular),
            bold: jb(&|n| n.contains("bold") && !n.contains("italic") && !n.contains("extra")),
            italic: jb(&|n| n.contains("italic") && n.contains("regular")).or_else(|| jb(&|n| n.ends_with("-italic.ttf"))),
        };
    }
    if let Some(regular) = exact(files, "cascadiamono.ttf") {
        return Mono { name: "Cascadia Mono", regular: Some(regular), bold: None, italic: exact(files, "cascadiamonoitalic.ttf") };
    }
    Mono {
        name: "Consolas",
        regular: exact(files, "consola.ttf"),
        bold: exact(files, "consolab.ttf"),
        italic: exact(files, "consolai.ttf"),
    }
}

fn load(def: &mut FontDefinitions, key: &str, path: &PathBuf) -> bool {
    match std::fs::read(path) {
        Ok(bytes) => {
            def.font_data.insert(key.to_string(), Arc::new(FontData::from_owned(bytes)));
            true
        }
        Err(e) => {
            eprintln!("nook: cannot read font {}: {e}", path.display());
            false
        }
    }
}

pub fn install(ctx: &Context) {
    let files = list(&font_dirs());
    let mut def = FontDefinitions::empty();
    let mono = pick_mono(&files);
    let symbols = exact(&files, "seguisym.ttf");
    eprintln!(
        "nook: fonts: ui={:?} mono={} regular={:?} bold={:?} italic={:?} symbols={:?}",
        exact(&files, "segoeui.ttf"),
        mono.name,
        mono.regular,
        mono.bold,
        mono.italic,
        symbols
    );

    let fam = |def: &mut FontDefinitions, family: FontFamily, keys: Vec<&str>| {
        def.families.insert(family, keys.into_iter().filter(|k| def.font_data.contains_key(*k)).map(String::from).collect());
    };
    let has_ui = exact(&files, "segoeui.ttf").is_some_and(|p| load(&mut def, "ui", &p));
    let has_mono = mono.regular.as_ref().is_some_and(|p| load(&mut def, "mono", p));
    let has_bold = mono.bold.as_ref().is_some_and(|p| load(&mut def, "mono-b", p));
    let has_italic = mono.italic.as_ref().is_some_and(|p| load(&mut def, "mono-i", p));
    let has_sym = symbols.as_ref().is_some_and(|p| load(&mut def, "symbols", p));

    fam(&mut def, FontFamily::Proportional, vec!["ui", "symbols", "mono"]);
    fam(&mut def, FontFamily::Monospace, vec!["mono", "symbols", "ui"]);
    fam(&mut def, FontFamily::Name(MONO_BOLD.into()), vec!["mono-b", "mono", "symbols", "ui"]);
    fam(&mut def, FontFamily::Name(MONO_ITALIC.into()), vec!["mono-i", "mono", "symbols", "ui"]);
    if !(has_ui || has_mono || has_bold || has_italic || has_sym) {
        eprintln!("nook: no system fonts found, text will not render");
    }
    ctx.set_fonts(def);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(names: &[&str]) -> Vec<(String, PathBuf)> {
        names.iter().map(|n| (n.to_string(), PathBuf::from(n))).collect()
    }

    #[test]
    fn jetbrains_wins_then_cascadia_then_consolas() {
        let all = files(&["consola.ttf", "cascadiamono.ttf", "jetbrainsmono-regular.ttf", "jetbrainsmono-bold.ttf"]);
        let m = pick_mono(&all);
        assert_eq!(m.name, "JetBrains Mono");
        assert_eq!(m.bold, Some(PathBuf::from("jetbrainsmono-bold.ttf")));
        assert_eq!(pick_mono(&files(&["consola.ttf", "cascadiamono.ttf"])).name, "Cascadia Mono");
        let c = pick_mono(&files(&["consola.ttf", "consolab.ttf", "consolai.ttf"]));
        assert_eq!((c.name, c.bold, c.italic), ("Consolas", Some("consolab.ttf".into()), Some("consolai.ttf".into())));
    }
}
