//! `vijver widget …`: the tools for widget authors, in Vijver itself, so they need no
//! Node and always match the Vijver you run (its compiler, its `vijver/ui`).
//!
//!   vijver widget new <folder> [--name "My widget"] [--backend powershell|node]
//!   vijver widget dev [folder]     load it into the running Vijver until Ctrl+C
//!   vijver widget check [folder]   what Vijver would refuse, and what it asks for
//!   vijver widget pack [folder] [--out <folder>]   <id>-<version>.zip, to share
//!   vijver widget types [folder]   TypeScript declarations for your editor
//!
//! The folder is the current one unless given. In a release build, `vijver.com`
//! (console.rs) runs these so a terminal waits for them.

use std::io::{BufRead, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use nsh_core::element::description::SetDescription;
use serde_json::{Value, json};

use crate::services::{widget_dev, widget_install, widget_watch};
use crate::widgets::{self, Asks};

const USAGE: &str = "\
Tools for making Vijver widgets (https://vijver-shell.app/build/widget-api/).

Usage:
  vijver widget new <folder> [--name \"My widget\"] [--backend powershell|node]
      A new widget in <folder>: widget.json, index.tsx, an icon, a README and the
      TypeScript setup. --backend adds a backend program with the protocol wired up.
  vijver widget dev [folder]
      Show the widget in the running Vijver's sidebar, straight from its folder, until
      Ctrl+C. Every save reloads it; compile errors and its log show here.
  vijver widget check [folder]
      Check widget.json and compile the widget as Vijver would; list what it asks for.
  vijver widget pack [folder] [--out <folder>]
      Check it, then zip it as <id>-<version>.zip, ready for Install from .zip.
  vijver widget types [folder]
      Write the TypeScript declarations of nsh, nsh/base and vijver/ui into .vijver/
      for your editor (dev, check and new do this too).

The folder is the current one unless given.";

pub fn main(args: &[String]) -> i32 {
    attach_console();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match a.as_slice() {
        ["new", rest @ ..] => new(rest),
        ["dev", rest @ ..] => dev(rest),
        ["check", rest @ ..] => check(rest),
        ["pack", rest @ ..] => pack(rest),
        ["types", rest @ ..] => Options::parse(rest, &[]).and_then(|o| o.folder()).and_then(|dir| {
            let n = write_types(&dir)?;
            println!("Wrote {n} declaration files to {}", dir.join(".vijver").display());
            Ok(())
        }),
        [] | ["help" | "--help" | "-h"] => {
            println!("{USAGE}");
            Ok(())
        }
        [other, ..] => Err(format!("no command \"{other}\"\n\n{USAGE}")),
    };
    let _ = std::io::stdout().flush();
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    }
}

/// A release build is a windowed program: write to the console it was run from, and
/// hear Ctrl+C there.
fn attach_console() {
    #[cfg(not(debug_assertions))]
    // SAFETY: a plain call; without a console to attach to, output just goes unseen.
    unsafe {
        let _ = windows::Win32::System::Console::AttachConsole(windows::Win32::System::Console::ATTACH_PARENT_PROCESS);
    }
}

// ---------- arguments ----------

struct Options<'a> {
    positional: Vec<&'a str>,
    flags: Vec<(&'a str, &'a str)>,
}

impl<'a> Options<'a> {
    /// `rest` with `--flag value` pairs for the `flags` named, and positional words.
    fn parse(rest: &[&'a str], flags: &[&str]) -> Result<Self, String> {
        let mut out = Options { positional: Vec::new(), flags: Vec::new() };
        let mut it = rest.iter();
        while let Some(&word) = it.next() {
            if let Some(flag) = word.strip_prefix("--") {
                if !flags.contains(&flag) {
                    return Err(format!("no option --{flag}"));
                }
                let value = it.next().ok_or_else(|| format!("--{flag} needs a value"))?;
                out.flags.push((flag, value));
            } else {
                out.positional.push(word);
            }
        }
        if out.positional.len() > 1 {
            return Err(format!("one folder at most, not {}", out.positional.join(", ")));
        }
        Ok(out)
    }

    fn flag(&self, name: &str) -> Option<&'a str> {
        self.flags.iter().rev().find(|(f, _)| *f == name).map(|(_, v)| *v)
    }

    /// The widget folder: the one given, else the current one; it must have a widget.json.
    fn folder(&self) -> Result<PathBuf, String> {
        let dir = match self.positional.first() {
            Some(d) => PathBuf::from(d),
            None => std::env::current_dir().map_err(|e| e.to_string())?,
        };
        let dir = plain(&dir.canonicalize().map_err(|e| format!("{}: {e}", dir.display()))?);
        if !dir.join("widget.json").is_file() {
            return Err(format!("{} has no widget.json (vijver widget new <folder> makes one)", dir.display()));
        }
        Ok(dir)
    }
}

/// A canonical path without the `\\?\` prefix, as people read and type paths.
fn plain(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().trim_start_matches(r"\\?\"))
}

// ---------- new ----------

const TEMPLATE_INDEX: &str = include_str!("../assets/widget-template/index.tsx");
const TEMPLATE_INDEX_BACKEND: &str = include_str!("../assets/widget-template/index-backend.tsx");
const TEMPLATE_BACKEND_PS1: &str = include_str!("../assets/widget-template/backend.ps1");
const TEMPLATE_BACKEND_MJS: &str = include_str!("../assets/widget-template/backend.mjs");
const TEMPLATE_README: &str = include_str!("../assets/widget-template/README.md");
const TEMPLATE_ICON: &str = include_str!("../assets/widget-template/icon.svg");
const TEMPLATE_GITIGNORE: &str = include_str!("../assets/widget-template/gitignore");

/// A widget id from a folder name: lowercase letters, digits, `-` and `_`, at most 40.
fn id_from(folder: &str) -> String {
    let mut id = String::new();
    for c in folder.trim().chars() {
        match c {
            'a'..='z' | '0'..='9' | '-' | '_' => id.push(c),
            'A'..='Z' => id.push(c.to_ascii_lowercase()),
            ' ' | '.' => id.push('-'),
            _ => {}
        }
    }
    let id = id.trim_matches('-').chars().take(40).collect::<String>();
    id.trim_end_matches('-').to_string()
}

/// "my-clock" → "My clock".
fn name_from(id: &str) -> String {
    let words = id.replace(['-', '_'], " ");
    let mut chars = words.trim().chars();
    chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
}

/// "my-clock" → "MyClock", the component's name (a letter first).
fn component_from(id: &str) -> String {
    let name: String = id
        .split(['-', '_'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_ascii_uppercase().to_string() + c.as_str()).unwrap_or_default()
        })
        .collect();
    if name.starts_with(|c: char| c.is_ascii_alphabetic()) { name } else { format!("Widget{name}") }
}

fn new(rest: &[&str]) -> Result<(), String> {
    let o = Options::parse(rest, &["name", "backend"])?;
    let dir = PathBuf::from(o.positional.first().ok_or("which folder? vijver widget new <folder>")?);
    let folder = dir.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    let id = id_from(&folder);
    if id.is_empty() {
        return Err(format!("\"{folder}\" makes no widget id: name the folder with letters or digits"));
    }
    if widget_install::RESERVED.contains(&id.as_str()) {
        return Err(format!("\"{id}\" is a built-in widget's name: pick another folder name"));
    }
    let backend = match o.flag("backend") {
        None => None,
        Some(b @ ("powershell" | "node")) => Some(b),
        Some(other) => return Err(format!("--backend {other}: powershell or node")),
    };
    if dir.read_dir().is_ok_and(|mut d| d.next().is_some()) {
        return Err(format!("{} isn't empty", dir.display()));
    }
    let name = o.flag("name").map(str::to_string).unwrap_or_else(|| name_from(&id));
    let component = component_from(&id);

    let mut manifest = json!({
        "id": id,
        "name": name,
        "version": "0.1.0",
        "api": "native-1",
        "entry": "index.tsx",
        "icon": "icon.svg",
        "height": if backend.is_some() { 112 } else { 84 },
        "settings": [{ "key": "title", "label": "Title", "kind": "text", "default": name }],
    });
    let (backend_file, backend_source) = match backend {
        Some("powershell") => {
            manifest["backend"] = json!({ "program": "powershell", "args": ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "backend.ps1"] });
            (Some("backend.ps1"), TEMPLATE_BACKEND_PS1)
        }
        Some(_) => {
            manifest["backend"] = json!({ "program": "node", "args": ["backend.mjs"] });
            (Some("backend.mjs"), TEMPLATE_BACKEND_MJS)
        }
        None => (None, ""),
    };
    let fill = |text: &str| {
        text.replace("{{name}}", &name)
            .replace("{{id}}", &id)
            .replace("{{Component}}", &component)
            .replace("{{backend}}", backend_file.unwrap_or(""))
            .replace("{{backend_restart}}", if backend.is_some() { " and restarts its backend" } else { "" })
            .replace("{{backend_file}}", if backend.is_some() { ", its backend" } else { "" })
    };
    let mut files: Vec<(&str, String)> = vec![
        ("widget.json", serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())? + "\n"),
        ("index.tsx", fill(if backend.is_some() { TEMPLATE_INDEX_BACKEND } else { TEMPLATE_INDEX })),
        ("icon.svg", TEMPLATE_ICON.to_string()),
        ("README.md", fill(TEMPLATE_README)),
        (".gitignore", TEMPLATE_GITIGNORE.to_string()),
    ];
    if let Some(file) = backend_file {
        files.push((file, fill(backend_source)));
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for (file, text) in &files {
        std::fs::write(dir.join(file), text).map_err(|e| format!("{file}: {e}"))?;
    }
    let dir = plain(&dir.canonicalize().map_err(|e| e.to_string())?);
    write_types(&dir)?;
    println!("Made {name} ({id}) in {}", dir.display());
    println!();
    println!("Next:");
    println!("  cd \"{}\"", dir.display());
    println!("  vijver widget dev");
    Ok(())
}

// ---------- types ----------

/// `.vijver/tsconfig.json`, which the widget's own `tsconfig.json` extends: Vijver keeps
/// it current. As NSH's `.nsh/tsconfig.json` for apps, with Vijver's UI sets.
const TSCONFIG_BASE: &str = r#"// Written by `vijver widget types`, which keeps it current: the TypeScript settings
// of a Vijver widget. The widget's tsconfig.json extends it; set your own there.
{
  "compilerOptions": {
    "target": "ES2023",
    "lib": ["ES2023", "ESNext.Disposable"],
    "module": "ESNext",
    "moduleResolution": "Bundler",
    "jsx": "preserve",
    "jsxImportSource": "nsh",
    "strict": true,
    "noEmit": true,
    "isolatedModules": true,
    "skipLibCheck": true,
    "types": [],
    "paths": {
      "nsh": ["./types/nsh/index.d.ts"],
      "nsh/*": ["./types/nsh/*.d.ts"],
      "*": ["./types/*.d.ts"]
    }
  },
  "files": ["./types/nsh/globals.d.ts", "./types/nsh/tokens.d.ts"]
}
"#;

const TSCONFIG: &str = r#"{
  "extends": "./.vijver/tsconfig.json",
  "include": ["**/*.ts", "**/*.tsx"]
}
"#;

/// `tokens.d.ts`: the names `token()` takes in a widget, NSH's and Vijver's.
fn tokens_declaration() -> String {
    use std::collections::BTreeMap;
    let mut names: BTreeMap<String, &str> = BTreeMap::new();
    let defaults = nsh_base::Theme::default().into_tokens();
    for (n, _) in defaults.colors() {
        names.insert(n.to_string(), "string");
    }
    for (n, _) in defaults.numbers() {
        names.insert(n.to_string(), "number");
    }
    for (n, _) in defaults.fonts() {
        names.insert(n.to_string(), "string");
    }
    let vijver: Value = serde_json::from_str(&widgets::theme_json(&crate::theme::load("unthemed"))).unwrap_or_default();
    if let Some(map) = vijver.pointer("/cssVars/theme").and_then(Value::as_object) {
        for (n, v) in map {
            names.insert(n.clone(), if v.is_number() { "number" } else { "string" });
        }
    }
    let mut out = String::from("// Written by `vijver widget types`: the theme tokens a widget can read with token().\nimport \"nsh\";\n\ndeclare module \"nsh\" {\n  interface Tokens {\n");
    for (name, ty) in names {
        out.push_str(&format!("    {name:?}: {ty};\n"));
    }
    out.push_str("  }\n}\n");
    out
}

/// Write `.vijver/types` (the declarations of `nsh`, `nsh/base` and `vijver/ui`) and
/// `.vijver/tsconfig.json` in `dir`, and a `tsconfig.json` if it has none. The number
/// of declaration files.
pub fn write_types(dir: &Path) -> Result<usize, String> {
    let sets: Vec<SetDescription> = widgets::ui_sets().iter().map(SetDescription::from).collect();
    let mut definitions = nsh_js::type_definitions(&sets);
    definitions.push(("nsh/tokens.d.ts".to_string(), tokens_declaration()));
    let root = dir.join(".vijver");
    let types = root.join("types");
    // What an older Vijver wrote and this one doesn't goes.
    let _ = std::fs::remove_dir_all(&types);
    for (path, body) in &definitions {
        let file = types.join(path);
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&file, body).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    std::fs::write(root.join("tsconfig.json"), TSCONFIG_BASE).map_err(|e| e.to_string())?;
    let own = dir.join("tsconfig.json");
    if !own.exists() {
        std::fs::write(&own, TSCONFIG).map_err(|e| e.to_string())?;
    }
    Ok(definitions.len())
}

// ---------- check ----------

struct Report {
    id: String,
    manifest: Value,
    entry: String,
    compiled: Result<(), String>,
    compile_time: Duration,
    panel: Option<(String, Result<(), String>, Duration)>,
    notes: Vec<String>,
}

impl Report {
    fn name(&self) -> &str {
        self.manifest.get("name").and_then(Value::as_str).unwrap_or(&self.id)
    }

    fn version(&self) -> &str {
        self.manifest.get("version").and_then(Value::as_str).unwrap_or("")
    }
}

/// The widget in `dir` as Vijver sees it: its manifest checked as an install checks it
/// (an error here is final), then compiled.
fn inspect(dir: &Path) -> Result<Report, String> {
    let (id, manifest) = widget_install::check(dir)?;
    let entry = widgets::entry_of(dir, &manifest).ok_or("no TSX module: \"entry\" names a .tsx file in the folder (index.tsx by default)")?;
    let started = Instant::now();
    let compiled = widgets::compile(dir, &entry).map(|_| ());
    let compile_time = started.elapsed();
    let panel = match widgets::panel_of(dir, &manifest)? {
        Some(spec) => {
            let p_started = Instant::now();
            let p_compiled = widgets::compile_panel(dir, &spec.entry).map(|_| ());
            Some((spec.entry, p_compiled, p_started.elapsed()))
        }
        None => None,
    };
    let mut notes = Vec::new();
    if manifest.get("version").and_then(Value::as_str).is_none() {
        notes.push("no \"version\": updates and Settings show it as unknown".into());
    }
    match manifest.get("icon").and_then(Value::as_str) {
        None => notes.push("no \"icon\": the collapsed card shows the name's first letter".into()),
        Some(icon) if !dir.join(icon).is_file() => notes.push(format!("the icon \"{icon}\" isn't in the folder")),
        _ => {}
    }
    Ok(Report { id, manifest, entry, compiled, compile_time, panel, notes })
}

/// What a widget asks for that needs the user's OK, as lines.
fn asks_lines(manifest: &Value) -> Vec<String> {
    let asks = Asks::of(manifest);
    let mut out = Vec::new();
    if !asks.fetch.is_empty() {
        out.push(format!("the network: {}", asks.fetch.join(", ")));
    }
    if !asks.exec.is_empty() {
        out.push(format!("running programs: {}", asks.exec.join(", ")));
    }
    if let Some(b) = asks.backend {
        out.push(format!("a backend: {b}"));
    }
    out
}

fn print_report(r: &Report) {
    println!("✓ widget.json: {} {} ({})", r.name(), r.version(), r.id);
    match &r.compiled {
        Ok(()) => println!("✓ {} compiles ({} ms)", r.entry, r.compile_time.as_millis()),
        Err(e) => println!("✗ {} doesn't compile:\n{}", r.entry, indent(e)),
    }
    if let Some((entry, compiled, time)) = &r.panel {
        match compiled {
            Ok(()) => println!("✓ {entry} (panel) compiles ({} ms)", time.as_millis()),
            Err(e) => println!("✗ {entry} (panel) doesn't compile:\n{}", indent(e)),
        }
    }
    for note in &r.notes {
        println!("! {note}");
    }
    // Checked by widget_install::check above, so this parses.
    let commands = widgets::commands_of(&r.manifest).unwrap_or_default();
    if !commands.is_empty() {
        let names: Vec<&str> = commands.iter().map(|(n, _)| n.as_str()).collect();
        println!("✓ commands: {} (vijver ipc widget {} <command>)", names.join(", "), r.id);
    }
    let asks = asks_lines(&r.manifest);
    if !asks.is_empty() {
        println!("  Asks for (needs your OK in Settings → Sidebar):");
        for a in asks {
            println!("    {a}");
        }
    }
}

fn indent(text: &str) -> String {
    text.trim_matches(['\n', '\r']).lines().map(|l| format!("    {l}")).collect::<Vec<_>>().join("\n")
}

fn check(rest: &[&str]) -> Result<(), String> {
    let dir = Options::parse(rest, &[])?.folder()?;
    let report = inspect(&dir)?;
    let _ = write_types(&dir);
    print_report(&report);
    report.compiled.map_err(|_| format!("{} doesn't compile", report.entry))?;
    if let Some((entry, Err(_), _)) = report.panel {
        return Err(format!("{entry} doesn't compile"));
    }
    Ok(())
}

// ---------- pack ----------

/// The files `pack` puts in the zip: everything but what live reload ignores too (dot
/// files and folders such as `.vijver` and `.git`, `node_modules`, `data`, `cache`,
/// `logs`, logs, temporary files and zips), as paths inside the folder.
fn files_to_pack(dir: &Path) -> Result<Vec<(PathBuf, String)>, String> {
    fn walk(at: &Path, inside: &mut Vec<String>, out: &mut Vec<(PathBuf, String)>) -> Result<(), String> {
        let mut entries: Vec<_> = std::fs::read_dir(at).map_err(|e| format!("{}: {e}", at.display()))?.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let name = entry.file_name().to_string_lossy().to_string();
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            inside.push(name.clone());
            let parts: Vec<&str> = inside.iter().map(String::as_str).collect();
            if kind.is_dir() {
                // A folder counts if a file directly in it would.
                let probe: Vec<&str> = parts.iter().copied().chain(["probe"]).collect();
                if widget_watch::counts(&probe) {
                    walk(&entry.path(), inside, out)?;
                }
            } else if kind.is_file() && widget_watch::counts(&parts) {
                out.push((entry.path(), parts.join("/")));
            }
            inside.pop();
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(dir, &mut Vec::new(), &mut out)?;
    Ok(out)
}

fn pack(rest: &[&str]) -> Result<(), String> {
    let o = Options::parse(rest, &["out"])?;
    let dir = o.folder()?;
    let report = inspect(&dir)?;
    print_report(&report);
    report.compiled.as_ref().map_err(|_| format!("{} doesn't compile: fix it before packing", report.entry))?;
    if let Some((entry, Err(_), _)) = &report.panel {
        return Err(format!("{entry} doesn't compile: fix it before packing"));
    }
    let files = files_to_pack(&dir)?;
    if files.len() > widget_install::MAX_FILES {
        return Err(format!("{} files: Vijver installs at most {}", files.len(), widget_install::MAX_FILES));
    }
    let bytes: u64 = files.iter().filter_map(|(p, _)| p.metadata().ok()).map(|m| m.len()).sum();
    if bytes > widget_install::MAX_BYTES {
        return Err(format!("{} MB: Vijver installs at most {} MB", bytes / 1024 / 1024, widget_install::MAX_BYTES / 1024 / 1024));
    }
    let out_dir = o.flag("out").map(PathBuf::from).unwrap_or_else(|| dir.clone());
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    let version = if report.version().is_empty() { "0.0.0" } else { report.version() };
    let zip_path = out_dir.join(format!("{}-{version}.zip", report.id));
    let file = std::fs::File::create(&zip_path).map_err(|e| format!("{}: {e}", zip_path.display()))?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (path, name) in &files {
        zip.start_file(name.as_str(), options).map_err(|e| e.to_string())?;
        let data = std::fs::read(path).map_err(|e| format!("{name}: {e}"))?;
        zip.write_all(&data).map_err(|e| e.to_string())?;
    }
    zip.finish().map_err(|e| e.to_string())?;
    let size = zip_path.metadata().map(|m| m.len()).unwrap_or(0);
    println!("✓ Packed {} files into {} ({} KB)", files.len(), zip_path.display(), size.div_ceil(1024));
    println!("  Install it from Settings → Sidebar → Install from .zip…");
    Ok(())
}

// ---------- dev ----------

static STOP: AtomicBool = AtomicBool::new(false);

/// Ctrl+C, Ctrl+Break or the terminal closing: stop at the next turn of the loop.
unsafe extern "system" fn on_ctrl(_event: u32) -> windows::core::BOOL {
    STOP.store(true, Ordering::SeqCst);
    windows::core::BOOL(1)
}

/// Hand `args` to the running Vijver (`vijver ipc …`).
fn ipc(args: &[&str]) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let status = std::process::Command::new(exe).arg("ipc").args(args).status().map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err("Vijver didn't take the command".into()) }
}

/// A line of Vijver's log about widget `id`, as `dev` shows it; None for other lines.
fn log_line(line: &str, id: &str) -> Option<String> {
    // [2026-12-04T14:38:05Z INFO  vijver::services::widget_backend] widget counter: started
    let (head, message) = line.split_once("] ")?;
    let level = head.split_whitespace().nth(1).unwrap_or("");
    let rest = message.strip_prefix(&format!("widget {id}"))?;
    let rest = rest.strip_prefix(':').or_else(|| rest.strip_prefix(' '))?.trim_start();
    // A compile error starts on the next line (this command shows its own), and each
    // start lists the capabilities again.
    if rest.is_empty() || rest.starts_with("starting with capabilities") {
        return None;
    }
    let mark = match level {
        "WARN" | "ERROR" => "!",
        _ => "·",
    };
    Some(format!("{mark} {rest}"))
}

fn dev(rest: &[&str]) -> Result<(), String> {
    let dir = Options::parse(rest, &[])?.folder()?;
    let report = inspect(&dir)?;
    let _ = write_types(&dir);
    print_report(&report);
    if !crate::ipc::running() {
        return Err("Vijver isn't running: start it, then run this again".into());
    }
    let id = report.id.clone();
    if widget_dev::id_of(&dir).as_deref() != Ok(id.as_str()) {
        return Err("widget.json changed while checking it".into());
    }

    // Follow the log from here on.
    let log_path = crate::paths::log_file();
    let mut log_at = log_path.metadata().map(|m| m.len()).unwrap_or(0);

    // SAFETY: registers a handler that only sets a flag.
    unsafe {
        let _ = windows::Win32::System::Console::SetConsoleCtrlHandler(Some(on_ctrl), true);
    }
    let dir_text = dir.to_string_lossy().to_string();
    ipc(&["widget", "link", &dir_text, &std::process::id().to_string()])?;
    println!();
    println!("Showing {} at the top of your sidebar. Saving reloads it; Ctrl+C stops.", report.name());
    println!();

    // Changes to the folder: compiled here too, so an error shows at once.
    let (tx, rx) = std::sync::mpsc::channel();
    let mut watcher = notify::recommended_watcher(tx).map_err(|e| e.to_string())?;
    use notify::Watcher;
    watcher.watch(&dir, notify::RecursiveMode::Recursive).map_err(|e| e.to_string())?;

    let started = Instant::now();
    let mut confirmed = false;
    let mut changed_at: Option<Instant> = None;
    loop {
        if STOP.load(Ordering::SeqCst) {
            let _ = ipc(&["widget", "unlink", &dir_text]);
            println!("Stopped: {} is out of the sidebar.", report.name());
            return Ok(());
        }
        if !crate::ipc::running() {
            println!("Vijver quit.");
            return Ok(());
        }
        // New log lines about this widget.
        if let Ok(mut file) = std::fs::File::open(&log_path) {
            let len = file.metadata().map(|m| m.len()).unwrap_or(0);
            if len < log_at {
                log_at = 0; // A new log.
            }
            if len > log_at && file.seek(SeekFrom::Start(log_at)).is_ok() {
                let mut reader = std::io::BufReader::new(file);
                let mut line = String::new();
                while reader.read_line(&mut line).map(|n| n > 0).unwrap_or(false) {
                    if !line.ends_with('\n') {
                        break; // Half written: read it next time.
                    }
                    log_at += line.len() as u64;
                    if line.contains(&format!("widget {id}: linked for development")) {
                        confirmed = true;
                    } else if line.contains(&format!("widget {id}: compiled")) || line.contains(&format!("widget {id}: files changed")) {
                        // Shown as this command's own compile line.
                    } else if let Some(shown) = log_line(line.trim_end(), &id) {
                        println!("{shown}");
                    } else if line.contains("widget dev: ") {
                        println!("! {}", line.trim_end().split_once("widget dev: ").map(|(_, m)| m).unwrap_or(""));
                    }
                    line.clear();
                }
            }
        }
        if !confirmed && started.elapsed() > Duration::from_secs(5) {
            confirmed = true;
            println!("! The running Vijver didn't confirm the link: widget dev needs Vijver 0.6 or later running.");
        }
        // Saves, settled.
        while let Ok(event) = rx.try_recv() {
            if let Ok(event) = event {
                let counts = event.paths.iter().any(|p| p.strip_prefix(&dir).is_ok_and(|rest| {
                    let parts: Vec<&str> = rest.components().filter_map(|c| c.as_os_str().to_str()).collect();
                    widget_watch::counts(&parts)
                }));
                if counts && !matches!(event.kind, notify::EventKind::Access(_)) {
                    changed_at = Some(Instant::now());
                }
            }
        }
        if changed_at.is_some_and(|t| t.elapsed() > Duration::from_millis(300)) {
            changed_at = None;
            match inspect(&dir) {
                Ok(r) => match &r.compiled {
                    Ok(()) => println!("✓ {} compiled ({} ms), reloading", r.entry, r.compile_time.as_millis()),
                    Err(e) => println!("✗ {} doesn't compile:\n{}", r.entry, indent(e)),
                },
                Err(e) => println!("✗ {e}"),
            }
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_a_folder() {
        assert_eq!(id_from("My Clock"), "my-clock");
        assert_eq!(id_from("weather.v2"), "weather-v2");
        assert_eq!(id_from("ünïcode!"), "ncode");
        assert_eq!(name_from("my-clock"), "My clock");
        assert_eq!(component_from("my-clock"), "MyClock");
        assert_eq!(component_from("2fa_codes"), "Widget2faCodes");
    }

    #[test]
    fn log_lines_about_one_widget() {
        let line = "[2026-12-04T14:38:05Z INFO  vijver::services::widget_backend] widget my-clock: backend started (powershell)";
        assert_eq!(log_line(line, "my-clock").as_deref(), Some("· backend started (powershell)"));
        let warn = "[2026-12-04T14:38:05Z WARN  vijver::services::widget_backend] widget my-clock backend: not JSON: hi";
        assert_eq!(log_line(warn, "my-clock").as_deref(), Some("! backend: not JSON: hi"));
        assert_eq!(log_line(line, "clock"), None);
        assert_eq!(log_line("[2026-12-04T14:38:05Z WARN  vijver::widgets] widget my-clock: ", "my-clock"), None);
        assert_eq!(log_line("[2026-12-04T14:38:05Z INFO  vijver] widget my-clocks: x", "my-clock"), None);
    }

    #[test]
    fn options() {
        let o = Options::parse(&["here", "--out", "dist"], &["out"]).unwrap();
        assert_eq!(o.positional, ["here"]);
        assert_eq!(o.flag("out"), Some("dist"));
        assert!(Options::parse(&["--nope", "x"], &["out"]).is_err());
        assert!(Options::parse(&["a", "b"], &[]).is_err());
    }
}

