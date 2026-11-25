# Rupnow

A light, fast code editor for **Rust, C and Python** with a **one-button Run**. Written in Rust (egui),
Catppuccin Mocha by default, built on the code from your DevRust and Diadochi projects.

## One button, three languages

Press **F5** (or the green Run button). Rupnow looks at the file you are editing:

| Language | What happens |
|---|---|
| **Rust** | inside a Cargo project: `cargo build`, then runs the binary. A lone `.rs` file: `rustc`, then runs it. |
| **C** | `gcc` (or `cc`/`clang`) with `-Wall -Wextra`, `-lm` added for you, then runs it. Prompts without a newline show up immediately. |
| **Python** | makes a private `.venv`, finds what you `import`, `pip install`s anything missing, then runs. |

Also: **Ctrl+B** build only, **F6** check only (no run), **Shift+F5** stop. Output streams live, and
errors land in a clickable Problems list. Type input for your program in the stdin box under the console.

### Python without the pip pain

Linux blocks `pip install` outside a virtualenv (PEP 668), so Rupnow never touches the system Python.
It keeps a `.venv` in your project (or one shared environment for loose scripts), scans your imports
(`import cv2` -> installs `opencv-python`, `PIL` -> `Pillow`, ...), installs a `requirements.txt` if present,
and if something still turns out to be missing at runtime it installs it and re-runs. On Debian/Ubuntu it
also installs `python3-venv` for you if needed.

> Heads up: a *typo* in an import name is installed from PyPI like any other name. Every install is printed
> in the console, and you can switch the whole thing off in Customize > Python.

## Autofill (Settings > Editor > Autofill, on by default)

**Auto-closing:** typing `(` `[` `{` `"` `'` inserts the pair and puts the cursor inside; typing the closer steps over it;
Backspace between an empty pair removes both; selecting text and typing a bracket or quote wraps it.
In **C** it also adds the semicolon for you:

| You type | You get |
|---|---|
| `typedef struct {` | `typedef struct { } Name;` (Enter opens the body, **Tab** jumps to `Name` selected) |
| `struct Point {` / `enum Color {` | `{ };` |
| `int a[] = {` | `{ };` |
| `#include <` | `<>` |

**Tab snippets:** type a trigger at the start of a line, press **Tab**, then Tab again to hop between the blanks.

| C | Rust | Python |
|---|---|---|
| `typedef` `struct` `enum` `union` `main` `inc` `def` `if` `else` `for` `while` `switch` `printf` `fn` | `main` `fn` `pfn` `struct` `enum` `impl` `if` `for` `while` `match` `test` `derive` | `def` `class` `main` `ifmain` `if` `for` `while` `with` `try` |

`typedef` + Tab gives:
```c
typedef struct {
    |            <- cursor here; Tab ->  Name (selected)  ->  Tab -> after the semicolon
} Name;
```
Add your own in `src/snippets.rs` (one line each).

## No terminal window

Windows: Rupnow is built as a GUI program, so double-clicking `rupnow.exe` opens only the editor (compilers and `pip`
run hidden too). If it ever crashes, the reason is in `%APPDATA%\Rupnow\crash.log`.
Linux: launching from the app menu never shows a terminal. Starting it from a terminal (`rupnow file.c`) detaches
immediately and frees the terminal; use `rupnow --foreground` to keep it attached for debugging.

## Compilers: installed for you, and updatable

On first launch Rupnow checks for Rust, a C compiler and Python and offers to install what is missing.
It also installs a missing tool automatically the first time you press Run (switch off in Customize > Toolchains).

| | Linux | Windows |
|---|---|---|
| **C** | `build-essential` / `gcc` through your package manager (one password prompt via `pkexec`) | WinLibs GCC via `winget`; falls back to downloading it directly |
| **Python** | normally already there; `python3`, `python3-venv`, `pip` installed if not | Python 3.12 via `winget` |
| **Rust** | `rustup` (no root) | `rustup` with the GNU host, so **no Visual Studio needed** |

Existing installs are detected first, including Dev-C++/MinGW, MSYS2 and `~/.cargo/bin`. **Tools > Update all
toolchains** runs `rustup update`, upgrades GCC/Python (package manager or `winget`), and re-checks.
The status bar shows what was found; **Tools > Install missing toolchains** does it on demand.

## Getting the `.exe` and the `.deb`

I could not compile in the sandbox where this was written, so no binaries are included. Two easy ways:

**GitHub Actions (recommended).** Push this folder to a GitHub repo. `.github/workflows/release.yml` builds
both on every push and attaches them to a Release when you push a tag (`git tag v0.1.0 && git push --tags`):
- `rupnow.exe`: single portable file, icon embedded, nothing to install.
- `rupnow_0.1.0_amd64.deb`: `sudo apt install ./rupnow_0.1.0_amd64.deb`. It *Recommends* `build-essential`,
  `python3-venv`, `rustc`, `cargo`, `curl`, so apt installs the compiler stack together with the editor.

**By hand.**
```bash
# Linux  (needs Rust 1.76+)
cargo build --release
packaging/build-deb.sh            # -> dist/rupnow_0.1.0_amd64.deb
./install.sh                      # or: per-user install, no root

# Windows (PowerShell, native)
cargo build --release             # -> target\release\rupnow.exe

# Windows exe cross-built from Linux (needs gcc-mingw-w64-x86-64)
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```
`cargo test` runs unit tests for the import scanner, gcc/traceback parsers, console and editor helpers.

## Shortcuts

`F5` run · `Ctrl+B` build · `F6` check · `Shift+F5` stop · `Ctrl+S` save · `Ctrl+Shift+S` save as ·
`Ctrl+O` open file · `Ctrl+Shift+O` open folder · `Ctrl+P` quick open · `Ctrl+N` new · `Ctrl+W` close tab ·
`Ctrl+PgUp/PgDn` switch tab · `Ctrl+/` toggle comment · `Tab`/`Shift+Tab` indent/dedent · `Ctrl+Shift+E` explorer ·
`Tab` snippet / next blank · `Ctrl+,` customize · `Ctrl +/-/0` zoom

## Notes and limits

- Linux file dialogs use the XDG desktop portal (present on GNOME/KDE). On a minimal window manager, install
  `xdg-desktop-portal-gtk`, or open files with `rupnow path/to/file` and `Ctrl+P`.
- The console is a pipe, not a terminal: programs that need a real TTY (curses, colour auto-detection) won't behave
  as in a terminal. Rust's `print!` without `flush()` is held back by Rust itself.
- Not yet: find/replace, multi-cursor, LSP/autocomplete, split panes, git. Good next steps.
- Config: `~/.config/Rupnow/settings.json` (Windows: `%APPDATA%\Rupnow`). Shared Python env and downloaded
  toolchains: `~/.local/share/Rupnow` (Windows: `%LOCALAPPDATA%\Rupnow`).
