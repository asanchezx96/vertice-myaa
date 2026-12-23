//! Turns recordings into text on the user's own computer, with faster-whisper: nothing is sent
//! anywhere. What to install depends on what each computer has, so Vértice looks at it, says
//! which option suits it best and why, and installs the one the user picks.
//!
//! Everything goes in its own folder (%LOCALAPPDATA%\<app>\speech): a Python environment and
//! the models, except those already in the usual place of Hugging Face, which are used from there.
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cli::{hidden, kill_tree};
use crate::engine::lock;
use crate::folders::in_path;
use crate::i18n::{es, lang, tr};
use crate::util::{read_json, write_atomic, Result};

const SCRIPT: &str = include_str!("../speech.py");
/// Versions known to work together.
const PACKAGES: [&str; 3] = ["faster-whisper==1.2.1", "ctranslate2==4.8.2", "av==14.2.0"];
const NVIDIA_PACKAGES: [&str; 2] = ["nvidia-cublas-cu12==12.*", "nvidia-cudnn-cu12==9.*"];
/// What they take to download, in MB.
const PACKAGES_MB: u32 = 150;
const NVIDIA_MB: u32 = 1300;
/// Oldest NVIDIA driver for Windows that runs CUDA 12.
const DRIVER_MIN: f32 = 527.0;

pub const AUDIO: [&str; 14] = ["mp3", "m4a", "wav", "ogg", "oga", "opus", "flac", "aac", "wma", "webm", "mp4", "mkv", "mov", "amr"];

pub fn is_audio(p: &Path) -> bool {
    p.extension().is_some_and(|e| AUDIO.iter().any(|a| e.eq_ignore_ascii_case(a)))
}

// ---------------- what this computer has ----------------

#[derive(Serialize, Clone, Debug, PartialEq, Default, specta::Type)]
pub struct Machine {
    pub cpu: String,
    pub threads: u32,
    pub ram_gb: u32,
    /// NVIDIA graphics card, "" if there is none: the only kind this can use.
    pub gpu: String,
    #[specta(type = specta_typescript::Number)]
    pub vram_gb: f32,
    #[specta(type = specta_typescript::Number)]
    pub driver: f32,
    pub free_gb: u32,
}

/// "NVIDIA GeForce RTX 3050, 8192, 566.03": the card with the most memory.
fn parse_smi(out: &str) -> Option<(String, f32, f32)> {
    out.lines()
        .filter_map(|l| {
            let mut p = l.split(',').map(str::trim);
            let (name, mem, driver) = (p.next()?, p.next()?.parse::<f32>().ok()?, p.next()?);
            let driver = driver.splitn(3, '.').take(2).collect::<Vec<_>>().join(".").parse().ok()?;
            Some((name.to_string(), (mem / 102.4).round() / 10.0, driver))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

fn machine(dir: &Path) -> Machine {
    static CARD: OnceLock<Option<(String, f32, f32)>> = OnceLock::new();
    let card = CARD.get_or_init(|| {
        let exe = in_path(&["nvidia-smi.exe"])?;
        let out = hidden(Command::new(exe).args(["--query-gpu=name,memory.total,driver_version", "--format=csv,noheader,nounits"]).stdin(Stdio::null())).output().ok()?;
        parse_smi(&String::from_utf8_lossy(&out.stdout))
    });
    let (gpu, vram_gb, driver) = card.clone().unwrap_or_default();
    let disk = dir.ancestors().find(|a| a.exists()).unwrap_or(dir);
    Machine {
        cpu: crate::win::cpu_name(),
        threads: std::thread::available_parallelism().map_or(1, |n| n.get() as u32),
        ram_gb: crate::win::memory_gb(),
        gpu,
        vram_gb,
        driver,
        free_gb: crate::win::free_gb(disk),
    }
}

// ---------------- what suits it ----------------

struct Kind {
    id: &'static str,
    model: &'static str,
    gpu: bool,
    mb: u32,
    /// Minutes for an hour of audio, as measured: on 12 threads of a laptop processor of 2023,
    /// or on a laptop card with 4 GB.
    minutes: f32,
}

const KINDS: [Kind; 4] = [
    Kind { id: "best-gpu", model: "mobiuslabsgmbh/faster-whisper-large-v3-turbo", gpu: true, mb: 1620, minutes: 2.0 },
    Kind { id: "best", model: "mobiuslabsgmbh/faster-whisper-large-v3-turbo", gpu: false, mb: 1620, minutes: 13.0 },
    Kind { id: "light", model: "Systran/faster-whisper-small", gpu: false, mb: 485, minutes: 5.0 },
    Kind { id: "tiny", model: "Systran/faster-whisper-base", gpu: false, mb: 145, minutes: 2.5 },
];

#[derive(Serialize, Clone, Debug, PartialEq, specta::Type)]
pub struct SpeechOption {
    pub id: String,
    /// The one that suits this computer best.
    pub best: bool,
    /// Uses the graphics card.
    pub gpu: bool,
    /// What is left to download, in MB.
    pub download_mb: u32,
    /// Minutes to turn an hour of audio into text, more or less; measured once it has been used.
    #[specta(type = specta_typescript::Number)]
    pub minutes: f32,
    pub measured: bool,
}

fn can_use_gpu(m: &Machine) -> bool {
    m.vram_gb >= 3.5 && m.driver >= DRIVER_MIN
}

/// Whether `k` can run here, and with room to spare to be the one to recommend.
fn fits(k: &Kind, m: &Machine, have_model: bool) -> (bool, bool) {
    let disk = 1 + (if have_model { 0 } else { k.mb } + PACKAGES_MB * 3 + if k.gpu { NVIDIA_MB * 3 / 2 } else { 0 }) / 1000;
    let room = m.free_gb >= disk;
    match k.id {
        "best-gpu" => (can_use_gpu(m) && room, m.free_gb >= disk + 4),
        "best" => (m.ram_gb >= 6 && room, m.threads >= 8 && m.ram_gb >= 8 && m.free_gb >= disk + 3),
        "light" => (m.ram_gb >= 3 && room, m.threads >= 4 && m.ram_gb >= 4),
        _ => (room, true),
    }
}

/// The options for a computer, the most accurate first. `cached`: the models it already has.
fn options_for(m: &Machine, cached: &dyn Fn(&str) -> bool) -> Vec<SpeechOption> {
    let mut found = false;
    KINDS
        .iter()
        .filter_map(|k| {
            let have = cached(k.model);
            let (can, well) = fits(k, m, have);
            if !can {
                return None;
            }
            let best = well && !found;
            found |= best;
            let used = (m.threads as f32 * 0.6).max(4.0).min(m.threads.max(1) as f32);
            let minutes = if k.gpu { k.minutes } else { k.minutes * 12.0 / used };
            Some(SpeechOption {
                id: k.id.into(),
                best,
                gpu: k.gpu,
                download_mb: PACKAGES_MB + if have { 0 } else { k.mb } + if k.gpu { NVIDIA_MB } else { 0 },
                minutes: (minutes * 2.0).round().max(1.0) / 2.0,
                measured: false,
            })
        })
        .collect()
}

// ---------------- installing and using it ----------------

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
struct Saved {
    /// Id of what is installed, "" for nothing.
    option: String,
    /// Seconds of audio per second of work, as measured here.
    speed: f64,
}

#[derive(Serialize, Clone, Debug, specta::Type)]
pub struct SpeechView {
    /// Id of what is installed, "" for nothing.
    pub using: String,
    /// What the installation is doing, "" when there is none.
    pub installing: String,
    pub error: String,
    pub machine: Machine,
    pub options: Vec<SpeechOption>,
}

#[derive(Default)]
struct State {
    installing: String,
    error: String,
    pid: u32,
    stopped: bool,
}

pub struct Speech {
    dir: PathBuf,
    state: Mutex<State>,
    /// Loading the model while the user dictates, to be given what they said.
    ready: Mutex<Option<Child>>,
}

pub struct Piece {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

pub struct Transcript {
    pub seconds: f64,
    pub pieces: Vec<Piece>,
}

fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default()
}

/// Where Hugging Face keeps the models of every program.
fn shared_models() -> PathBuf {
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
    var("HF_HUB_CACHE").or_else(|| var("HF_HOME").map(|h| h.join("hub"))).unwrap_or_else(|| home().join(".cache").join("huggingface").join("hub"))
}

fn has_model(hub: &Path, model: &str) -> bool {
    let snaps = hub.join(format!("models--{}", model.replace('/', "--"))).join("snapshots");
    std::fs::read_dir(snaps).into_iter().flatten().flatten().any(|e| e.path().join("model.bin").exists())
}

/// Python 3.10 to 3.13 of 64 bits, able to make an environment: the versions the packages have.
fn python() -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    if let Some(py) = in_path(&["py.exe"]) {
        if let Ok(out) = hidden(Command::new(py).arg("-0p").stdin(Stdio::null())).output() {
            found.extend(python_paths(&String::from_utf8_lossy(&out.stdout)));
        }
    }
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default();
    found.extend([12, 13, 11, 10].iter().map(|v| local.join(format!(r"Programs\Python\Python3{v}\python.exe"))));
    // Not the one in WindowsApps: it may only be a shortcut to the Store.
    found.extend(in_path(&["python.exe"]).filter(|p| !p.to_string_lossy().contains("WindowsApps")));
    let check = "import sys, venv, ensurepip; sys.exit(0 if (3, 10) <= sys.version_info[:2] <= (3, 13) and sys.maxsize > 2**32 else 1)";
    found
        .into_iter()
        .filter(|p| p.is_file())
        .find(|p| hidden(Command::new(p).args(["-c", check]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())).status().is_ok_and(|s| s.success()))
}

/// The paths in what `py -0p` prints.
fn python_paths(out: &str) -> Vec<PathBuf> {
    out.lines().filter_map(|l| l.find(":\\").and_then(|i| l.get(i.checked_sub(1)?..))).map(|p| PathBuf::from(p.trim())).collect()
}

impl Speech {
    pub fn new(app_local_dir: &Path) -> Self {
        Speech { dir: app_local_dir.join("speech"), state: Default::default(), ready: Default::default() }
    }

    fn env_python(&self) -> PathBuf {
        self.dir.join("env").join("Scripts").join("python.exe")
    }

    fn saved(&self) -> Saved {
        let s: Saved = read_json(&self.dir.join("speech.json")).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        if KINDS.iter().any(|k| k.id == s.option) && self.env_python().is_file() {
            s
        } else {
            Saved::default()
        }
    }

    fn save(&self, s: &Saved) {
        if let Ok(b) = serde_json::to_vec(s) {
            let _ = write_atomic(&self.dir.join("speech.json"), &b);
        }
    }

    pub fn ready(&self) -> bool {
        !self.saved().option.is_empty() && lock(&self.state).installing.is_empty()
    }

    fn own_models(&self) -> PathBuf {
        self.dir.join("models")
    }

    /// The folder that has the model, or the one to download it to.
    fn hub_for(&self, model: &str) -> PathBuf {
        let shared = shared_models();
        if has_model(&shared, model) {
            shared
        } else {
            self.own_models()
        }
    }

    pub fn view(&self) -> SpeechView {
        let machine = machine(&self.dir);
        let saved = self.saved();
        let mut options = options_for(&machine, &|m| has_model(&self.hub_for(m), m));
        for o in &mut options {
            if o.id == saved.option {
                o.download_mb = 0;
                if saved.speed > 0.0 {
                    o.minutes = ((60.0 / saved.speed) * 2.0).round().max(1.0) as f32 / 2.0;
                    o.measured = true;
                }
            }
        }
        let st = lock(&self.state);
        SpeechView { using: saved.option, installing: st.installing.clone(), error: st.error.clone(), machine, options }
    }

    /// What the agent is told, so the user can ask it what suits them.
    pub fn describe(&self) -> String {
        let v = self.view();
        let m = &v.machine;
        let card = if m.gpu.is_empty() { "no NVIDIA graphics card".to_string() } else { format!("graphics card {} with {} GB", m.gpu, m.vram_gb) };
        let mut s = format!("Computer: {}, {} threads, {} GB of memory, {card}, {} GB free on disk.\n", m.cpu, m.threads, m.ram_gb, m.free_gb);
        for o in &v.options {
            let k = KINDS.iter().find(|k| k.id == o.id).map_or("", |k| k.model.split('/').nth(1).unwrap_or(""));
            s += &format!(
                "- \"{}\": {k}, about {} min per hour of audio, {} MB to download{}{}\n",
                title(&o.id),
                o.minutes,
                o.download_mb,
                if o.best { ", RECOMMENDED for this computer" } else { "" },
                if o.id == v.using { ", INSTALLED" } else { "" }
            );
        }
        s + "It is installed in the app, in Settings › Chat.\n"
    }

    fn step(&self, text: String, changed: &dyn Fn()) -> Result<()> {
        let mut st = lock(&self.state);
        if st.stopped {
            crate::bail!("{}", tr("Cancelled", "Cancelado"));
        }
        st.installing = text;
        drop(st);
        changed();
        Ok(())
    }

    /// Runs one step of the installation to its end; the error is the last thing it printed.
    fn run(&self, cmd: &mut Command) -> Result<()> {
        let mut child = hidden(cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped())).spawn().map_err(|e| e.to_string())?;
        lock(&self.state).pid = child.id();
        let err = last_lines(&mut child);
        let ok = child.wait().is_ok_and(|s| s.success());
        let mut st = lock(&self.state);
        st.pid = 0;
        if st.stopped {
            crate::bail!("{}", tr("Cancelled", "Cancelado"));
        }
        if !ok {
            crate::bail!("{}", if err.is_empty() { tr("The installation failed", "Falló la instalación").to_string() } else { err });
        }
        Ok(())
    }

    /// Installs an option. Blocks until it ends; `changed` is called at each step.
    pub fn install(&self, id: &str, changed: &dyn Fn()) -> Result<()> {
        let Some(k) = KINDS.iter().find(|k| k.id == id) else { crate::bail!("{}", tr("Unknown option", "Opción desconocida")) };
        {
            let mut st = lock(&self.state);
            if !st.installing.is_empty() {
                crate::bail!("{}", tr("It is already being installed", "Ya se está instalando"));
            }
            *st = State { installing: tr("Preparing…", "Preparando…").into(), ..Default::default() };
        }
        let done = self.install_steps(k, changed);
        {
            let mut st = lock(&self.state);
            st.installing.clear();
            st.error = done.as_ref().err().map(|e| e.0.clone()).unwrap_or_default();
        }
        if let Err(e) = &done {
            crate::util::log(format!("Speech: {}", e.0));
        }
        changed();
        done
    }

    fn install_steps(&self, k: &Kind, changed: &dyn Fn()) -> Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let py = self.env_python();
        // From one option to another, the environment stays.
        if !py.is_file() || self.saved().option.is_empty() {
            let base = match python() {
                Some(p) => p,
                None => {
                    let Some(winget) = in_path(&["winget.exe"]) else {
                        crate::bail!(
                            "{}",
                            tr(
                                "Python is missing. Install Python 3.12 from python.org and try again.",
                                "Falta Python. Instala Python 3.12 desde python.org y vuelve a intentarlo."
                            )
                        );
                    };
                    self.step(tr("Installing Python 3.12…", "Instalando Python 3.12…").into(), changed)?;
                    let agree = ["--accept-package-agreements", "--accept-source-agreements", "--disable-interactivity"];
                    self.run(Command::new(winget).args(["install", "--id", "Python.Python.3.12", "--exact", "--source", "winget", "--scope", "user", "--silent"]).args(agree))?;
                    python().ok_or(tr(
                        "Python was installed but could not be found. Restart Vértice and try again.",
                        "Python se instaló, pero no se encontró. Reinicia Vértice y vuelve a intentarlo.",
                    ))?
                }
            };
            delete_whole(&self.dir.join("env"))?;
            self.run(Command::new(base).args(["-m", "venv"]).arg(self.dir.join("env")))?;
        }
        let mb = PACKAGES_MB + if k.gpu { NVIDIA_MB } else { 0 };
        self.step(if es() { format!("Descargando los programas ({})…", size(mb)) } else { format!("Downloading the programs ({})…", size(mb)) }, changed)?;
        let gpu: &[&str] = if k.gpu { &NVIDIA_PACKAGES } else { &[] };
        self.run(Command::new(&py).args(["-m", "pip", "install", "--disable-pip-version-check", "--no-input", "--quiet", "--only-binary=:all:"]).args(PACKAGES).args(gpu))?;
        let hub = self.hub_for(k.model);
        if !has_model(&hub, k.model) {
            self.step(if es() { format!("Descargando el modelo de voz ({})…", size(k.mb)) } else { format!("Downloading the speech model ({})…", size(k.mb)) }, changed)?;
            self.run(self.script(&hub, false)?.args(["fetch", k.model]))?;
        }
        self.save(&Saved { option: k.id.into(), speed: 0.0 });
        Ok(())
    }

    /// The script, ready for its arguments.
    fn script(&self, hub: &Path, offline: bool) -> Result<Command> {
        let file = self.dir.join("speech.py");
        write_atomic(&file, SCRIPT.as_bytes())?;
        let mut cmd = Command::new(self.env_python());
        cmd.arg("-I").arg(&file).current_dir(&self.dir).env("HF_HUB_CACHE", hub).env("HF_HUB_DISABLE_TELEMETRY", "1").env("PYTHONIOENCODING", "utf-8");
        if offline {
            cmd.env("HF_HUB_OFFLINE", "1");
        }
        Ok(cmd)
    }

    /// Stops the installation on its way.
    pub fn cancel(&self) {
        let mut st = lock(&self.state);
        if !st.installing.is_empty() {
            st.stopped = true;
            if st.pid != 0 {
                kill_tree(st.pid);
            }
        }
    }

    /// Deletes what was installed here. The models other programs share are left alone.
    pub fn remove(&self) -> Result<()> {
        if !lock(&self.state).installing.is_empty() {
            crate::bail!("{}", tr("Wait for the installation to end", "Espera a que termine la instalación"));
        }
        delete_whole(&self.dir)
    }

    /// Turns a recording into text. `names`: how the names it may mention are written.
    /// `progress` gets how much is done, from 0 to 1; `started`, the process, to be able to stop it.
    pub fn transcribe(&self, audio: &Path, names: &str, started: &dyn Fn(u32), progress: &dyn Fn(f64)) -> Result<Transcript> {
        self.hear(self.begin(&audio.display().to_string(), names)?, started, progress)
    }

    /// Loads the model while the user speaks: it takes longer than turning a message into text.
    pub fn prepare(&self, names: &str) -> Result<()> {
        self.forget();
        *lock(&self.ready) = Some(self.begin("-", names)?);
        Ok(())
    }

    /// The user is not dictating after all.
    pub fn forget(&self) {
        if let Some(mut child) = lock(&self.ready).take() {
            kill_tree(child.id());
            let _ = child.wait();
        }
    }

    /// Turns what the user dictated into text, with what was prepared if it is still there.
    pub fn dictated(&self, audio: &Path, names: &str) -> Result<Transcript> {
        let prepared = lock(&self.ready).take().and_then(|mut child| {
            let given = child.stdin.take().is_some_and(|mut i| writeln!(i, "{}", audio.display()).is_ok());
            if !given {
                let _ = child.wait();
            }
            given.then_some(child)
        });
        match prepared {
            // Whatever went wrong while it was loading may go right on its own.
            Some(child) => self.hear(child, &|_| {}, &|_| {}).or_else(|_| self.transcribe(audio, names, &|_| {}, &|_| {})),
            None => self.transcribe(audio, names, &|_| {}, &|_| {}),
        }
    }

    /// Starts to transcribe `audio`; "-" if it is still to be known.
    fn begin(&self, audio: &str, names: &str) -> Result<Child> {
        let saved = self.saved();
        let Some(k) = KINDS.iter().find(|k| k.id == saved.option) else {
            crate::bail!("{}", tr("Nothing is installed to transcribe audio", "No hay nada instalado para transcribir audio"));
        };
        let mut cmd = self.script(&self.hub_for(k.model), true)?;
        cmd.arg(audio).args([k.model, if k.gpu { "cuda" } else { "cpu" }, lang(), names]);
        cmd.stdin(if audio == "-" { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS: it takes most of the processor.
            cmd.creation_flags(0x0800_0000 | 0x0000_4000);
        }
        Ok(cmd.spawn().map_err(|e| e.to_string())?)
    }

    /// Follows it until it ends.
    fn hear(&self, mut child: Child, started: &dyn Fn(u32), progress: &dyn Fn(f64)) -> Result<Transcript> {
        let mut saved = self.saved();
        let mut begun = std::time::Instant::now();
        started(child.id());
        let stdout = child.stdout.take();
        let errors = {
            let err = child.stderr.take();
            std::thread::spawn(move || tail(err))
        };
        let mut t = Transcript { seconds: 0.0, pieces: Vec::new() };
        let mut done = false;
        for line in stdout.into_iter().flat_map(|o| BufReader::new(o).lines()).map_while(|l| l.ok()) {
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            read_line(&v, &mut t);
            done |= v["done"] == true;
            if v["ready"] == true {
                begun = std::time::Instant::now(); // loading the model is not the work
            }
            if let Some(p) = t.pieces.last().filter(|_| t.seconds > 0.0) {
                progress((p.end / t.seconds).min(1.0));
            }
        }
        let _ = child.wait();
        let err = errors.join().unwrap_or_default();
        // Some of its files are gone: it counts as not installed, so it can be installed again.
        if !done && ["ModuleNotFoundError", "ImportError"].iter().any(|e| err.contains(e)) {
            crate::util::log(format!("Speech: {err}"));
            self.save(&Saved::default());
            crate::bail!(
                "{}",
                tr(
                    "What turns recordings into text is damaged. Install it again in Settings › Chat.",
                    "Lo que pasa las grabaciones a texto está dañado. Instálalo de nuevo en Ajustes › Chat."
                )
            );
        }
        if !done {
            crate::bail!("{}", if err.is_empty() { tr("The audio could not be transcribed", "No se pudo transcribir el audio").to_string() } else { err });
        }
        // Very short ones say little.
        if t.seconds > 60.0 {
            saved.speed = t.seconds / begun.elapsed().as_secs_f64().max(0.1);
            self.save(&saved);
        }
        Ok(t)
    }
}

/// Deletes a folder, or nothing of it if something in it is being used: half of it would be
/// worse than all.
fn delete_whole(dir: &Path) -> Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    let gone = dir.with_extension("old");
    let _ = std::fs::remove_dir_all(&gone);
    // Windows does not rename a folder with something open inside.
    if std::fs::rename(dir, &gone).is_err() {
        crate::bail!("{}", tr("It is being used. Wait until the recording is done and try again.", "Se está usando. Espera a que termine la grabación y vuelve a intentarlo."));
    }
    Ok(std::fs::remove_dir_all(&gone)?)
}

fn read_line(v: &Value, t: &mut Transcript) {
    if let Some(d) = v["duration"].as_f64() {
        t.seconds = d;
        t.pieces.clear(); // it starts over when the graphics card fails
    }
    if let Some(text) = v["text"].as_str().filter(|x| !x.is_empty()) {
        t.pieces.push(Piece { start: v["start"].as_f64().unwrap_or(0.0), end: v["end"].as_f64().unwrap_or(0.0), text: text.into() });
    }
}

fn last_lines(child: &mut Child) -> String {
    tail(child.stderr.take())
}

/// The last line with something to say of what a program writes to stderr.
fn tail(err: Option<impl Read>) -> String {
    let mut text = String::new();
    for l in err.into_iter().flat_map(|e| BufReader::new(e).split(b'\n')).map_while(|l| l.ok()) {
        let l = String::from_utf8_lossy(&l).trim().to_string();
        if !l.is_empty() && !l.starts_with("[notice]") {
            text = l;
        }
    }
    text.chars().take(400).collect()
}

/// How the page calls an option (ui/src/lib/i18n).
fn title(id: &str) -> &'static str {
    match id {
        "best-gpu" => tr("With the graphics card", "Con la tarjeta gráfica"),
        "best" => tr("With the processor", "Con el procesador"),
        "light" => tr("With the processor, light", "Con el procesador, ligera"),
        _ => tr("With the processor, minimal", "Con el procesador, mínima"),
    }
}

fn size(mb: u32) -> String {
    if mb >= 1000 {
        let gb = format!("{:.1} GB", f64::from(mb) / 1000.0);
        if es() {
            gb.replace('.', ",")
        } else {
            gb
        }
    } else {
        format!("{mb} MB")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pc(threads: u32, ram_gb: u32, vram_gb: f32, driver: f32, free_gb: u32) -> Machine {
        Machine { cpu: "CPU".into(), threads, ram_gb, gpu: if vram_gb > 0.0 { "NVIDIA".into() } else { String::new() }, vram_gb, driver, free_gb }
    }

    fn best(m: &Machine) -> String {
        let all = options_for(m, &|_| false);
        assert!(all.iter().filter(|o| o.best).count() <= 1);
        all.into_iter().find(|o| o.best).map(|o| o.id).unwrap_or_default()
    }

    #[test]
    fn recommends_by_what_each_computer_has() {
        assert_eq!(best(&pc(20, 32, 4.0, 573.4, 100)), "best-gpu");
        assert_eq!(best(&pc(20, 32, 4.0, 470.0, 100)), "best", "a driver too old for the card");
        assert_eq!(best(&pc(20, 32, 2.0, 573.4, 100)), "best", "a card without enough memory");
        assert_eq!(best(&pc(12, 16, 0.0, 0.0, 100)), "best");
        assert_eq!(best(&pc(4, 8, 0.0, 0.0, 100)), "light");
        assert_eq!(best(&pc(2, 4, 0.0, 0.0, 100)), "tiny");
        assert_eq!(best(&pc(20, 32, 8.0, 573.4, 5)), "light", "little space left");
        assert!(options_for(&pc(20, 32, 8.0, 573.4, 0), &|_| false).is_empty(), "no space at all");
    }

    #[test]
    fn deletes_all_or_nothing() {
        let dir = std::env::temp_dir().join(format!("vertice-speech-{}", std::process::id()));
        let lib = dir.join("env").join("lib");
        std::fs::create_dir_all(&lib).unwrap();
        for f in ["a.py", "b.pyd"] {
            std::fs::write(lib.join(f), "x").unwrap();
        }
        let used = std::fs::File::open(lib.join("b.pyd")).unwrap();
        assert!(delete_whole(&dir).is_err());
        assert!(lib.join("a.py").exists());
        drop(used);
        delete_whole(&dir).unwrap();
        assert!(!dir.exists() && !dir.with_extension("old").exists());
        delete_whole(&dir).unwrap();
    }

    #[test]
    fn options_say_what_they_cost() {
        let m = pc(20, 32, 4.0, 573.4, 100);
        let all = options_for(&m, &|x| x.ends_with("turbo"));
        assert_eq!(all.iter().map(|o| o.id.as_str()).collect::<Vec<_>>(), ["best-gpu", "best", "light", "tiny"]);
        assert_eq!(all[0].download_mb, PACKAGES_MB + NVIDIA_MB, "the model is already there");
        assert_eq!(all[2].download_mb, PACKAGES_MB + 485);
        // Fewer threads, more time.
        assert!(options_for(&pc(8, 16, 0.0, 0.0, 100), &|_| false)[0].minutes > all[1].minutes);
    }

    #[test]
    fn reads_what_the_tools_print() {
        assert_eq!(parse_smi("NVIDIA GeForce MX150, 2048, 531.79\nNVIDIA GeForce RTX 3050, 8192, 566.03\n"), Some(("NVIDIA GeForce RTX 3050".into(), 8.0, 566.03)));
        assert_eq!(parse_smi("NVIDIA-SMI has failed\n"), None);
        assert_eq!(
            python_paths(" -V:3.12 *        C:\\Py\\Python312\\python.exe\n -V:3.9  D:\\py39\\python.exe\nNo pythons\n"),
            [PathBuf::from("C:\\Py\\Python312\\python.exe"), "D:\\py39\\python.exe".into()]
        );
        let mut t = Transcript { seconds: 0.0, pieces: Vec::new() };
        for l in [
            r#"{"duration": 60.0, "gpu": true}"#,
            r#"{"start": 0, "end": 5, "text": "half"}"#,
            r#"{"duration": 60.0, "gpu": false}"#,
            r#"{"start": 0.5, "end": 5, "text": "whole"}"#,
        ] {
            read_line(&serde_json::from_str(l).unwrap(), &mut t);
        }
        assert_eq!((t.seconds, t.pieces.len(), t.pieces[0].text.as_str()), (60.0, 1, "whole"));
        assert!(is_audio(Path::new("a/B.MP3")) && !is_audio(Path::new("a.md")) && !is_audio(Path::new("mp3")));
    }
}
