// Rupnow: a light, fast code editor for Rust, C and Python.
// Windows: always build as a GUI program so no console window appears (debug builds included).
// Crashes are written to crash.log in the config folder, since there is no console to print to.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod chrome;
mod console;
mod customize;
mod dfd;
mod dfd_ui;
mod diagram;
mod diagram_ui;
mod doc;
mod editor;
mod explorer;
mod flow;
mod flow_ui;
mod git;
mod git_ui;
mod md_preview;
mod notebook;
mod notebook_ui;
mod plan_ui;
mod run;
mod settings;
mod settings_io;
mod snippets;
mod syntax;
mod theme;
mod vim;

use eframe::egui;
use std::path::PathBuf;

fn load_icon() -> Option<egui::IconData> {
    app::icon_data(&settings::load().app_icon)
}

fn install_crash_log() {
    std::panic::set_hook(Box::new(|info| {
        use std::io::Write;
        let dir = settings::config_dir();
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("crash.log")) {
            let _ = writeln!(f, "{info}");
        }
    }));
}

/// Linux: when started from a terminal (`rupnow file.c`), detach so the terminal is free and
/// closing it doesn't kill the editor. Use `--foreground` (or RUPNOW_FOREGROUND=1) to stay attached.
#[cfg(unix)]
fn detach_from_terminal() {
    use std::io::IsTerminal;
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    let stay = std::env::var_os("RUPNOW_FOREGROUND").is_some() || std::env::args().any(|a| a == "--foreground");
    if stay || !(std::io::stdout().is_terminal() || std::io::stdin().is_terminal()) {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        let started = Command::new(exe)
            .args(args)
            .env("RUPNOW_FOREGROUND", "1")
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok();
        if started {
            std::process::exit(0);
        }
    }
}
#[cfg(not(unix))]
fn detach_from_terminal() {}

fn main() -> eframe::Result<()> {
    detach_from_terminal();
    install_crash_log();
    let mut vp = egui::ViewportBuilder::default()
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([640.0, 400.0])
        .with_title("Rupnow")
        .with_app_id("rupnow");
    if let Some(icon) = load_icon() {
        vp = vp.with_icon(icon);
    }
    let opts = eframe::NativeOptions { viewport: vp, ..Default::default() };
    // files or folders passed on the command line (or by the desktop launcher); flags are ignored
    let args: Vec<PathBuf> = std::env::args_os().skip(1).filter(|a| !a.to_string_lossy().starts_with("--")).map(PathBuf::from).collect();
    eframe::run_native("Rupnow", opts, Box::new(move |cc| Ok(Box::new(app::App::new(cc, args)))))
}
