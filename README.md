# Rupnow

A light, fast code editor for **Rust, C, C++, HolyC, Python and Markdown** (plus data/config files) with a **one-button Run**. Written in Rust (egui),
Catppuccin Mocha by default, built on the code from your DevRust and Diadochi projects.

## One button, four languages (plus Markdown)

Press **F5** (or the green Run button). Rupnow looks at the file you are editing:

| Language | What happens |
|---|---|
| **Rust** | inside a Cargo project: `cargo build`, then runs the binary. A lone `.rs` file: `rustc`, then runs it. |
| **C** | `gcc` (or `cc`/`clang`) with `-Wall -Wextra`, `-lm` added for you, then runs it. Prompts without a newline show up immediately. |
| **C++** | `g++` (or `c++`/`clang++`), `-std=gnu++17` by default (change in Customize > C++), same flags and unbuffered prompts as C. |
| **HolyC** | `hcc` from [holyc-lang](https://github.com/Jamesbarford/holyc-lang) (Linux/macOS). Tools > Install HolyC compiler (experimental) downloads and builds it for you. |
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

## Markdown

`.md` files get their own highlighting (headings, **bold**, *italics*, `code`, links, lists, quotes, fenced blocks) and a
**live preview** panel on the right. **F5** toggles it. Snippets: `code`, `link`, `img`, `table`, `task` + Tab.

## Vim keybindings (Neovim-style)

Turn on in View > Vim keybindings (or right-click the editor, or Customize). The status bar shows the mode.
**Esc** or **Ctrl+[** leaves insert mode.

| | |
|---|---|
| Modes | Normal, Insert, Visual (`v`), Visual-line (`V`), command line (`:` and `/`) |
| Motions | `h j k l`, `w W b B e E`, `0 ^ $`, `gg G` (`50G`), `{ }`, `%`, `f F t T ; ,`, `n N`, `Ctrl-d/u`, all with counts |
| Operators | `d c y > <` with motions or objects: `dd cc yy >>`, `dw d$ 3dd`, `ciw`, `di(` `da"` `yi{`, `dap`-style `iw aw i( a( i{ i[ i" i'` |
| Other | `x X D C s S Y r ~ J p P u Ctrl-r o O i a I A`, `:w :q :wq :x :q! :42`, `/text` |
| Not yet | `.` repeat, macros, named registers, marks, `:s` |

Yanks also go to the system clipboard. Mouse clicks and arrow keys still work in Normal mode.

## Editor colors, the easy way

**Right-click any code**: the menu shows the color of the exact token under the pointer (keyword, string, function...)
with a picker, plus *All editor colors...* which opens a window with a **live preview** (Rust, C, C++, Python, Markdown),
the theme (Mocha/Macchiato/Frappe/Latte), the background shade, and a picker for every token. Changes apply instantly and are saved.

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

## Git, built in

Open the **Git** tab in the side panel (`Ctrl+Shift+G`). If Git is missing there is an **Install Git** button
(winget on Windows, your package manager on Linux). Then:

- **No repository yet?** *Initialize repository* (also writes a starter `.gitignore`), or paste a URL and *Clone*.
- **Branch** switcher, *Fetch / Pull / Push* (the first push sets the upstream for you), create a new branch.
- **Staged / Changes** lists with one-click stage, unstage and **diff** (colored); click a name to open the file.
- **Commit** or **Commit all**; if Git does not know who you are, a small form saves your name and email once.
- The status bar shows `git: branch ↑ahead ↓behind *changes`. Network calls run in the background and never ask for a
  password on a hidden terminal (credential helpers such as Git Credential Manager still work).

## Plan your project (notes in Markdown)

The **Plan** tab (side panel) keeps you organized without leaving the editor:

- **Open PLAN.md** (created from a template: Goal, Next steps, Done, Notes), **NOTES.md**, or **New dated note** (`notes/YYYY-MM-DD.md`).
- **Add a next step...** appends `- [ ] your step` to PLAN.md. Tick the checkbox in the panel to complete it.
- In the Markdown preview, **click a `[ ]` checkbox** to toggle it in the file.
- **TODO / FIXME scanner** lists every `TODO`, `FIXME` and `HACK` comment in the project; click one to jump to it.

## Two files at once (split view)

`Ctrl+\` opens a second editor pane next to the current one, so you can keep two files (or two projects)
visible while you work. Drag the divider to resize the panes; each pane scrolls and edits independently.
The tab of the file in the second pane is tinted, and the second pane's header has a `×` to close it.
`Ctrl+S` and the other editor shortcuts act on the pane you last clicked in.

## Flowcharts from your code

`Ctrl+Shift+F` (Tools > Flowchart of this file) draws a flowchart for the function under the cursor:
decisions, loops, branches and returns. Works for Rust, C, C++, HolyC and Python. Click a box to jump to its line;
pick another function from the list; **Copy Mermaid** / **Export Mermaid (.md)** for GitHub and docs, or **Export SVG**.
It reads the structure of your code heuristically (no compiler involved), so unusual constructs may look simplified.

## Data flow diagrams for the project

`Ctrl+Shift+D` (Tools > Project DFD) reads the whole workspace and draws a **data flow diagram**, from the
**Context** diagram down to **Level 0-3**:

- **Context**: your project as a single process, with the external entities it talks to (user, OS, network, Git, toolchain).
- **Level 0**: source modules as processes, calls between modules, and the data stores (files) they read and write.
- **Level 1**: the functions inside one module. **Level 2 / 3**: the call tree of one function, one level deeper each time.
- Pick the level and what to decompose at the top of the window. Processes are rounded, external entities are rectangles,
  data stores are open-ended boxes. Click a process to jump to its code, and export SVG or Mermaid like the flowchart.

## Diagram studio (flowchart / DFD / activity)

**Tools > Diagram studio...** is a small builder for diagrams that are not generated from code:

- Pick **Flowchart**, **DFD** or **Activity** and add nodes from the palette.
- Drag boxes on the canvas, **Auto layout** to tidy them, click a node to edit its label and kind,
  **Link from here** then click another node to add an arrow.
- Edit edge labels in the right panel, **Copy Mermaid**, **Export SVG**, or **Save / Load JSON**
  to keep the diagram.

## Make it yours: themes, backgrounds, icon, every part of the UI

**View > Interface studio** (also in Customize):

- **Colors of every part**: window and menu bars, side panels, editor background, text, buttons (normal / hover / pressed),
  borders, the Run and Stop buttons, line numbers, plus the accent color. Syntax colors live under *Editor colors* (or right-click code).
- **Layout**: spacing, border width, corner rounding, interface scale, font sizes, line height.
- **Background image** (PNG or JPEG): cover / contain / stretch, strength and panel opacity so it shows through the panels.
- **App icon**: pick your own PNG/JPEG for the window and taskbar. (The `.exe` file icon and the Linux launcher icon come
  from `assets/icon.ico` / `assets/icon.png` when you build or install.)
- **Export / import**: *Export theme...* saves your look (colors, fonts, background, spacing), *Export all settings...* saves everything
  except the open folder. Files are plain JSON (any file name). *Import...* merges a theme or settings file; unknown keys are ignored,
  and a bad file changes nothing. *Copy theme JSON* puts it on the clipboard.

## Data files, `.in` input files and more

`.in .out .ans .json .toml .yaml .yml .ini .cfg .conf .csv .tsv .log` open with data highlighting (comments, strings, numbers,
`key = value`, `[sections]`). Practice-problem style: put **`name.in` next to `name.c`** (or `input.txt`) and F5 feeds it to the
program's stdin automatically (the console shows `stdin <- name.in`). Turn off in Customize > Toolchains.

## Jupyter notebooks (.ipynb)

Open a `.ipynb` file like any other file. Rupnow shows the notebook as separate cell boxes, Colab-style:

- Each box has its cell type (Code / Markdown / Raw), **Run**, **Up**, **Down** and **×** (delete).
  Markdown cells render, and a click puts them back into edit mode.
- **+ Code** / **+ Markdown** at the bottom add cells. Code cells are highlighted as Python.
- The **Run** button in a cell executes the code cells up to that one (so it sees the cells above it);
  the main **Run** (`F5`) executes all code cells, with the usual venv / auto-install behavior.
- Saved outputs (stdout/stderr, results, errors, PNG/JPEG images) are shown under each cell, Colab-style;
  HTML outputs collapse and SVG images show a note. Editing a cell hides its old output.
- Saving writes the notebook JSON back. Outputs, execution counts and metadata of cells whose source did
  not change are preserved (even if you move the cell); edited cells start fresh.
- The document is still stored as the `# %% [markdown]` / `# %% [code]` text view, so it also works in the
  plain editor and in split view. Saving a plain Python tab as `.ipynb` wraps it into a notebook.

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
`Ctrl+\` split view · `Ctrl+PgUp/PgDn` switch tab · drag a selection past the edge to auto-scroll · `Ctrl+/` toggle comment · `Tab`/`Shift+Tab` indent/dedent · `Ctrl+Shift+E` explorer ·
`Ctrl+Shift+D` project DFD · `Ctrl+Shift+F` flowchart ·
`Tab` snippet / next blank · `Ctrl+,` customize · `Ctrl +/-/0` zoom

## Notes and limits

- Linux file dialogs use the XDG desktop portal (present on GNOME/KDE). On a minimal window manager, install
  `xdg-desktop-portal-gtk`, or open files with `rupnow path/to/file` and `Ctrl+P`.
- The console is a pipe, not a terminal: programs that need a real TTY (curses, colour auto-detection) won't behave
  as in a terminal. Rust's `print!` without `flush()` is held back by Rust itself.
- Not yet: find/replace, multi-cursor, LSP/autocomplete. Good next steps.
- Config: `~/.config/Rupnow/settings.json` (Windows: `%APPDATA%\Rupnow`). Shared Python env and downloaded
  toolchains: `~/.local/share/Rupnow` (Windows: `%LOCALAPPDATA%\Rupnow`).
