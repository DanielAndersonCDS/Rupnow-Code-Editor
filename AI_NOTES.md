# Layout (for AI-assisted edits: read this first, then open only the file you need)

```
src/main.rs            window, icon, command-line files
src/app.rs             App state, tabs/files, job start/stop/poll, shortcuts, per-frame update
src/chrome.rs          menu bar, tabs, status bar, welcome screen, dialogs
src/editor.rs          one document's editor: gutter, highlight, auto-close pairs, snippets, Tab/Enter/Ctrl+/
src/explorer.rs        file tree + Ctrl+P quick open
src/console.rs         Output/Problems panel and the Console line model (partial-line aware)
src/customize.rs       settings panel
src/git.rs             git CLI wrappers + status parser (pure logic, unit tested); src/git_ui.rs = the Git tab + diff window
src/plan_ui.rs         PLAN.md/notes helpers (add_task, toggle_task, today, scan_todos: tested) + the Plan tab
src/flow.rs            code -> flowchart: parse, layout, SVG/Mermaid export (pure logic, tested); src/flow_ui.rs = window
src/dfd.rs             project -> data flow diagram: scan, Context..Level 3, layout, SVG/Mermaid (pure logic, tested); src/dfd_ui.rs = window
src/diagram.rs         hand-built diagram model (flowchart/DFD/activity): layout, JSON, SVG/Mermaid (tested); src/diagram_ui.rs = studio
src/settings_io.rs     theme / settings JSON export + import (tested)
src/vim.rs             Vim engine (modes, motions, operators, registers, undo): pure logic, unit tested
src/md_preview.rs      Markdown live-preview renderer
src/notebook.rs        .ipynb <-> editable percent-format text; keeps outputs of unchanged cells (tested)
src/notebook_ui.rs     Colab-style cell boxes for notebooks (edit, add/remove/move, run a cell)
src/snippets.rs        Tab snippet templates + expander (pure logic, unit tested; add snippets here)
src/doc.rs             Doc (an open file) + hello-world templates
src/settings.rs        Settings struct, config/data/temp dirs, load/save
src/theme.rs           Catppuccin palettes, fonts, egui styling, syntax token slots
src/syntax/            mod.rs (Lang, highlight loop, kind_at) + rust/c/cpp/python/markdown tokenizers (cpp shares c.rs)
src/run/mod.rs         Job/Kind/Level/Msg types, run_job -> dispatch (installs missing tools first)
src/run/exec.rs        Runner: spawn, stream stdout/stderr, cancel; modes Plain/Interactive/CargoJson/RustcJson/Gcc
src/run/tools.rs       find rustc/cargo/gcc/python (incl. Windows locations), version strings, split_args
src/run/holyc.rs       HolyC via hcc
src/run/rust.rs        cargo vs rustc build + run
src/run/c.rs           gcc flags, -lm, unbuffered-stdout header, gcc diagnostics parser
src/run/python.rs      venv, import scan, pip install, retry on ModuleNotFoundError, traceback -> problem
src/run/pyenv.rs       pure helpers: parse_imports, pip_name map, project_root, venv_dir (unit tested)
src/run/toolchain.rs   install/update Rust, GCC, Python (pkexec+apt/dnf/pacman/zypper, winget, rustup)
```

## Rules
- UI code (`egui`) lives in app/chrome/editor/explorer/console/customize. `src/run/*` never touches widgets.
- Worker threads talk to the UI only through `Runner::say / send` (`Msg`). Never block the UI thread on a process.
- Console text from a process arrives as chunks (`Msg::Text`); whole lines use `Msg::Line`.
- Tokenizers are stateless `fn(&[u8], usize) -> Option<(kind, end)>`; a token must end on an ASCII byte or at EOF.
- Keep modules small. Prefer a new file over growing a big one.

## Add a language (e.g. Go)
1. `syntax/mod.rs`: add `Lang::Go`, extend `from_path/name/ext/comment`, add `syntax/go.rs` and a match arm in `highlight`.
2. `run/go.rs` with `pub fn run(&Job, &Runner) -> (bool, Option<i32>)`; add a match arm in `run/mod.rs::dispatch`.
3. `toolchain.rs`: add a `Want::Go`, `missing`, `needed_for`, and per-OS install steps; add a chip in `chrome.rs::status_ui`.
4. Settings fields in `settings.rs`, controls in `customize.rs`.

## Gotchas
- egui is pinned to `=0.29.1`; APIs change between versions. Match the existing calls when editing UI.
- When two shortcuts differ only by Shift, consume the Shift one first (`consume_key` matches logically).
