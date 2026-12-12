//! Spawning processes and streaming their output to the UI.
use super::{c::classify_gcc, Diag, Level, Msg};
use eframe::egui;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub type Slot = Arc<Mutex<Option<Child>>>;
pub type StdinSlot = Arc<Mutex<Option<ChildStdin>>>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// compilers/installers: no stdin, output streamed as it comes
    Plain,
    /// the user's own program: stdin is piped from the console box
    Interactive,
    /// cargo --message-format=json (stdout) 
    CargoJson,
    /// rustc --error-format=json (stderr)
    RustcJson,
    /// gcc/clang diagnostics on stderr
    Gcc,
}

#[derive(Default)]
pub struct Exec {
    pub code: Option<i32>,
    /// tail of stderr (used to spot ModuleNotFoundError and tracebacks)
    pub stderr: String,
    /// (source path, executable) from cargo
    pub exes: Vec<(String, String)>,
    pub spawn_failed: bool,
}

#[derive(Clone)]
pub struct Runner {
    pub tx: Sender<Msg>,
    pub ctx: egui::Context,
    pub child: Slot,
    pub stdin: StdinSlot,
    pub cancel: Arc<AtomicBool>,
    /// bytes to feed to the program's stdin (then close it), e.g. from `name.in`
    pub input: Option<Arc<Vec<u8>>>,
}

/// Hide the console window that would otherwise flash up on Windows.
pub fn quiet(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

fn read_lines(r: impl Read, mut f: impl FnMut(String)) {
    for l in BufReader::new(r).split(b'\n').map_while(Result::ok) {
        f(String::from_utf8_lossy(&l).trim_end_matches('\r').to_string());
    }
}

/// Decode bytes as UTF-8, keeping an incomplete trailing character for the next chunk.
fn decode(carry: &mut Vec<u8>, new: &[u8]) -> String {
    carry.extend_from_slice(new);
    let mut out = String::new();
    loop {
        let res = std::str::from_utf8(carry).map(|s| s.to_string()).map_err(|e| (e.valid_up_to(), e.error_len()));
        match res {
            Ok(s) => {
                out.push_str(&s);
                carry.clear();
                break;
            }
            Err((good, len)) => {
                out.push_str(&String::from_utf8_lossy(&carry[..good]));
                match len {
                    Some(n) => {
                        out.push('\u{FFFD}');
                        carry.drain(..good + n);
                    }
                    None => {
                        carry.drain(..good);
                        break;
                    }
                }
            }
        }
    }
    out
}

fn read_chunks(mut r: impl Read, mut f: impl FnMut(String)) {
    let mut buf = [0u8; 4096];
    let mut carry: Vec<u8> = Vec::new();
    loop {
        match r.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let s = decode(&mut carry, &buf[..n]);
                if !s.is_empty() {
                    f(s);
                }
            }
        }
    }
}

impl Runner {
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        self.ctx.request_repaint();
    }
    pub fn say(&self, lvl: Level, text: impl Into<String>) {
        self.send(Msg::Line(lvl, text.into()));
    }
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    pub fn exec(&self, mut cmd: Command, mode: Mode) -> Exec {
        let mut res = Exec::default();
        if self.cancelled() {
            return res;
        }
        quiet(&mut cmd);
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(if mode == Mode::Interactive { Stdio::piped() } else { Stdio::null() });
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| {
                let s = a.to_string_lossy();
                if s.contains('\n') {
                    "<code>".to_string()
                } else {
                    s.to_string()
                }
            })
            .collect();
        self.say(Level::Info, format!("> {} {}", cmd.get_program().to_string_lossy(), args.join(" ")));
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                self.say(Level::Err, format!("Could not start {}: {e}", cmd.get_program().to_string_lossy()));
                res.spawn_failed = true;
                return res;
            }
        };
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let mut child_stdin = child.stdin.take();
        if mode == Mode::Interactive && self.input.is_some() {
            if let (Some(data), Some(mut si)) = (self.input.clone(), child_stdin.take()) {
                std::thread::spawn(move || {
                    let _ = si.write_all(&data);
                });
            }
        }
        if let Ok(mut g) = self.stdin.lock() {
            *g = child_stdin;
        }
        if let Ok(mut g) = self.child.lock() {
            *g = Some(child);
        }
        let keep = Arc::new(Mutex::new(String::new()));
        let handle = stderr.map(|se| {
            let (me, k) = (self.clone(), keep.clone());
            std::thread::spawn(move || me.pump_stderr(se, mode, &k))
        });
        if let Some(so) = stdout {
            self.pump_stdout(so, mode, &mut res);
        }
        if let Some(h) = handle {
            let _ = h.join();
        }
        res.stderr = keep.lock().map(|g| g.clone()).unwrap_or_default();
        res.code = loop {
            if let Ok(mut g) = self.child.lock() {
                match g.as_mut().map(|c| c.try_wait()) {
                    Some(Ok(Some(st))) => {
                        *g = None;
                        break st.code().or(Some(-1));
                    }
                    Some(Err(_)) => {
                        *g = None;
                        break None;
                    }
                    None => break None,
                    Some(Ok(None)) => {}
                }
            }
            std::thread::sleep(Duration::from_millis(15));
        };
        if let Ok(mut g) = self.stdin.lock() {
            *g = None;
        }
        res
    }

    fn pump_stdout(&self, so: ChildStdout, mode: Mode, res: &mut Exec) {
        if mode == Mode::CargoJson {
            read_lines(so, |l| {
                if l.starts_with('{') {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&l) {
                        match v["reason"].as_str() {
                            Some("compiler-message") => self.report_rustc(&v["message"]),
                            Some("compiler-artifact") => {
                                if let Some(e) = v["executable"].as_str() {
                                    let src = v["target"]["src_path"].as_str().unwrap_or("").to_string();
                                    res.exes.push((src, e.to_string()));
                                }
                            }
                            _ => {}
                        }
                    }
                } else {
                    self.say(Level::Out, l);
                }
            });
        } else {
            read_chunks(so, |t| self.send(Msg::Text(Level::Out, t)));
        }
    }

    fn pump_stderr(&self, se: ChildStderr, mode: Mode, keep: &Arc<Mutex<String>>) {
        let remember = |s: &str| {
            if let Ok(mut g) = keep.lock() {
                g.push_str(s);
                if g.len() > 16_000 {
                    let cut = g.len() - 8_000;
                    let cut = (cut..g.len()).find(|i| g.is_char_boundary(*i)).unwrap_or(g.len());
                    g.drain(..cut);
                }
            }
        };
        match mode {
            Mode::RustcJson => read_lines(se, |l| {
                remember(&l);
                remember("\n");
                if l.starts_with('{') {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&l) {
                        self.report_rustc(&v);
                        return;
                    }
                }
                self.say(Level::Info, l);
            }),
            Mode::CargoJson => read_lines(se, |l| {
                remember(&l);
                remember("\n");
                let t = l.trim_start();
                let lvl = if t.starts_with("error") {
                    Level::Err
                } else if t.starts_with("warning") {
                    Level::Warn
                } else {
                    Level::Info
                };
                self.say(lvl, l);
            }),
            Mode::Gcc => {
                let mut last = Level::Info;
                read_lines(se, |l| {
                    remember(&l);
                    remember("\n");
                    let (lvl, diag) = classify_gcc(&l, last);
                    last = lvl;
                    if let Some(d) = diag {
                        self.send(Msg::Diag(d));
                    }
                    self.say(lvl, l);
                });
            }
            _ => read_chunks(se, |t| {
                remember(&t);
                self.send(Msg::Text(Level::Err, t));
            }),
        }
    }

    fn report_rustc(&self, m: &serde_json::Value) {
        let Some(level) = m.get("level").and_then(|x| x.as_str()) else { return };
        let msg = m.get("message").and_then(|x| x.as_str()).unwrap_or("");
        let rendered = m.get("rendered").and_then(|x| x.as_str()).unwrap_or(msg).trim_end().to_string();
        let lvl = match level {
            "error" | "error: internal compiler error" => Level::Err,
            "warning" => Level::Warn,
            _ => Level::Note,
        };
        self.say(lvl, rendered);
        if level == "error" || level == "warning" {
            let sp = m.get("spans").and_then(|s| s.as_array()).and_then(|a| a.iter().find(|s| s["is_primary"] == true));
            if let Some(sp) = sp {
                self.send(Msg::Diag(Diag {
                    level: level.to_string(),
                    msg: msg.to_string(),
                    file: sp["file_name"].as_str().unwrap_or("").to_string(),
                    line: sp["line_start"].as_u64().unwrap_or(0) as usize,
                    col: sp["column_start"].as_u64().unwrap_or(0) as usize,
                }));
            }
        }
    }
}
