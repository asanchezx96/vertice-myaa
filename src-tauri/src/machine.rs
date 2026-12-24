//! What the computer itself can tell, for when the chat is asked about it: which program and which
//! project have a port open, what there is in Docker, and who has used a program.
//!
//! The last one comes from the commands in the conversations of the agents, of any project: what
//! the user types in a terminal is kept nowhere with its hour. All of it is read here, so it can
//! be answered in any mode, and passwords are left out before it goes to the agent.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use chrono::NaiveDate;
use regex_lite::Regex;
use serde_json::Value;

use crate::activity::{self, local};
use crate::agents::{self, between, one_line, AgentTool};
use crate::chat::ChatArea;
use crate::cli::hidden;
use crate::context::{group_of, project_of};
use crate::engine::lock;
use crate::folders::{folder_name, within, Project};
use crate::notebook::{clip, fold, hide_secrets};
use crate::paths;
use crate::turns::prompt;
use crate::usage::read_new_lines;
use crate::util::{iso_to_ms, list_files, mtime_ms, now_ms};
use crate::win::{self, Process};

/// Days looked at first and, if nobody has used it in them and the user wants to know who, up to
/// how many.
const FIRST: i64 = 2;
const FAR: i64 = 30;
/// The conversations of a month may be several GB: what is not read by then is left.
const READ_FOR: Duration = Duration::from_secs(20);
const DOCKER_FOR: Duration = Duration::from_secs(8);
/// A question of this many words at most may go on with the message before.
const GOES_ON: usize = 8;
/// Files read at the same time.
const AT_ONCE: usize = 8;
/// Conversations told, and commands of each.
const TALKS: usize = 12;
const COMMANDS: usize = 4;
const MAX: usize = 24_000;

// ---------------- what is asked ----------------

#[derive(Default, Debug, Clone, PartialEq)]
pub struct Ask {
    ports: bool,
    /// The ports it names; none: all of them.
    numbers: Vec<u16>,
    docker: bool,
    /// Other programs it names.
    programs: Vec<String>,
    /// Words that may be one that is not installed as such, like what `npx` runs: only told if
    /// somebody has used it.
    maybe: Vec<String>,
    /// It wants to know who, and not only how it is.
    who: bool,
    days: Option<(NaiveDate, NaiveDate)>,
}

/// Words that are also the name of some program.
const NOT_PROGRAMS: [&str; 22] = [
    "code", "convert", "date", "find", "help", "host", "label", "link", "more", "net", "path", "print", "replace", "script", "sort", "start", "test", "time", "tree", "where",
    "who", "whoami",
];

/// What the message wants to know of the computer, if it is about it.
pub fn asked(text: &str, today: NaiveDate) -> Option<Ask> {
    read(text, today, &is_program)
}

/// What a short question wants to know when it goes on with the message before, `last`, which was
/// about the computer: "and the 5173?".
pub fn goes_on(text: &str, last: &str, today: NaiveDate) -> Option<Ask> {
    if text.split_whitespace().count() > GOES_ON {
        return None;
    }
    let mut ask = asked(last, today)?;
    let more: Vec<u16> = text.split(|c: char| !c.is_alphanumeric()).filter_map(|w| w.parse().ok()).filter(|n| *n > 0).collect();
    if ask.ports && !more.is_empty() {
        ask.numbers = more;
    }
    ask.days = activity::days(text, today).or(ask.days);
    Some(ask)
}

fn read(text: &str, today: NaiveDate, is_program: &dyn Fn(&str) -> bool) -> Option<Ask> {
    let q = fold(text);
    let words: Vec<&str> = q.split(|c: char| !(c.is_alphanumeric() || "-_.+".contains(c))).map(|w| w.trim_matches(['.', '-', '_'])).filter(|w| !w.is_empty()).collect();
    let is = |list: &[&str]| words.iter().any(|w| list.contains(w));
    let begins = |list: &[&str]| words.iter().any(|w| list.iter().any(|k| w.starts_with(k)));

    let port = |w: &str| ["puerto", "puertos", "port", "ports", "localhost", "127.0.0.1"].contains(&w);
    let on = begins(&["levantad", "corriendo", "encendid", "prendid", "running", "abiert", "escuchando", "listening"]);
    let servers = on && is(&["servidor", "servidores", "server", "servers"]);
    let ports = words.iter().any(|w| port(w)) || servers;
    let mut numbers: Vec<u16> = Vec::new();
    let mut after = false;
    for w in words.iter().filter(|_| ports) {
        match w.parse::<u16>() {
            Ok(n) if after && n > 0 => numbers.push(n),
            _ => after = port(w) || (after && ["y", "e", "o", "u", "and", "or", "el", "los", "numero", "number"].contains(w)),
        }
    }
    numbers.dedup();

    let of_whom = [
        "agente",
        "agentes",
        "proyecto",
        "proyectos",
        "conversacion",
        "sesion",
        "programa",
        "proceso",
        "agent",
        "agents",
        "project",
        "projects",
        "conversation",
        "session",
        "program",
        "process",
        "app",
    ];
    let who = is(&["quien", "quienes", "who"]) || words.windows(2).any(|w| ["que", "cual", "which", "what"].contains(&w[0]) && of_whom.contains(&w[1]));
    // In a question about code, a container is something else.
    let containers = is(&["contenedores", "containers"]) || (is(&["contenedor", "container"]) && (who || on));
    let docker = begins(&["docker"]) || containers;

    let verb = |w: &str| {
        ["usa", "usan", "usaba", "usaban", "uso", "usaron", "usado", "usando", "use", "uses", "used", "using", "ran", "run", "runs"].contains(&w)
            || [
                "ejecut", "corri", "corre", "lanz", "levant", "abri", "abre", "arranc", "inici", "cerr", "cierr", "apag", "running", "start", "launch", "open", "clos", "stop",
                "kill",
            ]
            .iter()
            .any(|k| w.starts_with(k))
    };
    let used = words.iter().any(|w| verb(w));
    let (mut programs, mut maybe): (Vec<String>, Vec<String>) = Default::default();
    for w in words.iter().filter(|w| who && used && w.len() > 1 && !w.starts_with("docker") && !NOT_PROGRAMS.contains(w)) {
        if w.parse::<f64>().is_ok() || programs.iter().chain(&maybe).any(|p| p == w) {
            continue;
        }
        if is_program(w) {
            programs.push((*w).to_string());
        } else if w.len() > 3 && !w.starts_with("quien") && !of_whom.contains(w) && !verb(w) {
            maybe.push((*w).to_string());
        }
    }
    programs.truncate(3);
    maybe.truncate(6);
    if ports || docker || !programs.is_empty() {
        maybe.clear();
    }
    let any = ports || docker || !programs.is_empty() || !maybe.is_empty();
    any.then(|| Ask { ports, numbers, docker, programs, maybe, who, days: activity::days(text, today) })
}

/// Something with that name can be run here, or is running.
fn is_program(name: &str) -> bool {
    let there = |dir: PathBuf| ["exe", "cmd", "bat", "ps1"].iter().any(|x| dir.join(format!("{name}.{x}")).is_file());
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(there)) || win::processes().iter().any(|p| stem(&p.name) == name)
}

/// "Node.exe" → "node".
fn stem(name: &str) -> String {
    let n = name.to_lowercase();
    n.strip_suffix(".exe").unwrap_or(&n).to_string()
}

// ---------------- what is running ----------------

/// Where to look for whose each thing is.
#[derive(Clone, Copy)]
pub struct Known<'a> {
    pub projects: &'a [Project],
    pub groups: &'a [ChatArea],
    /// Where the chat itself works, and how what it asks begins.
    pub own: &'a Path,
    pub system: &'a str,
}

impl Known<'_> {
    /// "project shop (Garden), folder C:\p\shop".
    fn place(&self, dir: &str) -> String {
        let dir = dir.trim_end_matches('\\');
        match project_of(self.projects, Path::new(dir)) {
            Some(p) => match group_of(&p.dirs, self.groups) {
                "" => format!("project {}, folder {dir}", p.name),
                g => format!("project {} ({g}), folder {dir}", p.name),
            },
            None => format!("folder {dir}"),
        }
    }
}

fn hour(ms: i64) -> String {
    local(ms).map(|t| t.format("%m-%d %H:%M").to_string()).unwrap_or_default()
}

/// Who opened a program: the first above it that is not a terminal or something that only runs
/// others. "" if it is gone.
fn opened_by(pid: u32, all: &HashMap<u32, Process>) -> String {
    const BETWEEN: [&str; 14] = ["cmd", "powershell", "pwsh", "bash", "sh", "conhost", "openconsole", "node", "npm", "npx", "bun", "deno", "cargo", "py"];
    let Some(mut at) = all.get(&pid) else { return String::new() };
    let own = stem(&at.name);
    for _ in 0..12 {
        let Some(up) = all.get(&at.parent).filter(|p| p.pid != at.pid && p.pid != 0) else { return String::new() };
        // Its number is now of another, which began later.
        if let (Some(a), Some(b)) = (win::process_since(up.pid), win::process_since(at.pid)) {
            if a > b {
                return String::new();
            }
        }
        let name = stem(&up.name);
        if name != own && !BETWEEN.contains(&name.as_str()) {
            return match name.as_str() {
                "claude" => "the agent Claude Code".into(),
                "codex" => "the agent Codex".into(),
                "agy" => "the agent Antigravity".into(),
                "code" => "VS Code".into(),
                "windowsterminal" => "a terminal".into(),
                "explorer" => "Windows (its menu, its desktop or when it starts)".into(),
                _ => up.name.clone(),
            };
        }
        at = up;
    }
    String::new()
}

/// A process as it is told, or None if Windows does not let it be looked at. `long`: with its
/// command almost whole.
fn process(pid: u32, all: &HashMap<u32, Process>, known: &Known, long: bool) -> Option<String> {
    let (dir, command) = win::process_place(pid)?;
    let name = all.get(&pid).map_or("", |p| p.name.as_str());
    let mut s = format!("{name} (process {pid}), {}", known.place(&dir));
    // A server started from another place says in its command whose it is.
    if project_of(known.projects, Path::new(dir.trim_end_matches('\\'))).is_none() {
        let named = |p: &&Project| p.dirs.iter().any(|d| command.to_lowercase().replace('/', "\\").contains(&format!("{}\\", d.to_string_lossy().to_lowercase())));
        if let Some(p) = known.projects.iter().find(named) {
            s += &format!(", its command is of the project {}", p.name);
        }
    }
    if let Some(t) = win::process_since(pid) {
        s += &format!(", since {}", hour(t));
    }
    let by = opened_by(pid, all);
    if !by.is_empty() {
        s += &format!(", opened by {by}");
    }
    Some(format!("{s}. Command: {}", one_line(&hide_secrets(&command), if long { 400 } else { 160 })))
}

/// The ports that are open: the ones asked for or all. Also, of the ones asked for, which are
/// free, and whether Docker has any.
fn ports(ask: &Ask, all: &HashMap<u32, Process>, known: &Known) -> (String, Vec<u16>, bool) {
    let open: Vec<_> = win::listeners().into_iter().filter(|l| ask.numbers.is_empty() || ask.numbers.contains(&l.port)).collect();
    let name = |pid: u32| all.get(&pid).map_or("?", |p| p.name.as_str());
    let docker = open.iter().any(|l| ["com.docker.backend", "wslrelay", "docker-proxy"].contains(&stem(name(l.pid)).as_str()));
    // Each program once, with all of its ports.
    let mut by: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    for l in &open {
        by.entry(l.pid).or_default().push(format!("{}{}", l.port, if l.local { " (only from this computer)" } else { "" }));
    }
    let (mut own, mut rest, mut quiet) = (String::new(), String::new(), BTreeMap::<&str, Vec<String>>::new());
    for (pid, list) in by {
        match process(pid, all, known, !ask.numbers.is_empty()) {
            Some(p) if p.contains("project ") => own += &format!("- {}: {p}\n", list.join(", ")),
            Some(p) => rest += &format!("- {}: {p}\n", list.join(", ")),
            None => quiet.entry(name(pid)).or_default().extend(list),
        }
    }
    let free: Vec<u16> = ask.numbers.iter().filter(|n| !open.iter().any(|l| l.port == **n)).copied().collect();
    let mut s = format!("## Ports open right now\n{own}{rest}");
    if !quiet.is_empty() {
        s += &format!(
            "- Of Windows, its services or a program run as administrator, whose folder cannot be seen: {}\n",
            quiet.iter().map(|(n, l)| format!("{n} {}", l.join(", "))).collect::<Vec<_>>().join("; ")
        );
    }
    for n in &free {
        s += &format!("- {n}: nobody has it open, it is free\n");
    }
    (s, free, docker)
}

// ---------------- Docker ----------------

/// What a program says, if it ends well and in time.
fn output(cmd: &mut Command, time: Duration) -> Option<String> {
    let mut child = hidden(cmd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut out = child.stdout.take()?;
    let reading = std::thread::spawn(move || {
        let mut s = Vec::new();
        out.read_to_end(&mut s).map(|_| s)
    });
    let begun = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let s = reading.join().ok()?.ok()?;
                return status.success().then(|| String::from_utf8_lossy(&s).into_owned());
            }
            Ok(None) if begun.elapsed() < time => std::thread::sleep(Duration::from_millis(30)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// What is asked of `docker ps` of each one, with tabs in between.
const CONTAINER: &str = "{{.Names}}\t{{.Image}}\t{{.State}}\t{{.Status}}\t{{.Ports}}\t{{.Label \"com.docker.compose.project.working_dir\"}}";

/// The containers: with `numbers`, only the ones that have one of those ports.
fn containers(list: &str, numbers: &[u16], known: &Known) -> String {
    let mut out = String::new();
    for l in list.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        let [name, image, state, status, ports, dir] = f[..] else { continue };
        if !numbers.is_empty() && !numbers.iter().any(|n| ports.contains(&format!(":{n}->"))) {
            continue;
        }
        out += &format!("- {name} (image {image}): {state}, {status}");
        if !ports.is_empty() {
            out += &format!("; ports {}", one_line(ports, 160));
        }
        out += &if dir.trim().is_empty() { "; not from a compose file, so it does not say of which project it is\n".into() } else { format!("; {}\n", known.place(dir.trim())) };
    }
    out
}

/// When Docker Desktop was closed for the last time, by its own log.
fn closed(log: &str) -> Option<i64> {
    let line = log.lines().rev().find(|l| l.contains("backend process exited"))?;
    iso_to_ms(between(line, "[", "]")?)
}

fn docker(numbers: &[u16], known: &Known) -> String {
    let head = "## Docker\n";
    let mut cmd = Command::new("docker");
    if let Some(list) = output(cmd.args(["ps", "-a", "--format", CONTAINER]), DOCKER_FOR) {
        let s = containers(&list, numbers, known);
        return format!("{head}It is running. Its containers:\n{}", if s.is_empty() { "- None.\n" } else { &s });
    }
    let running = win::processes().iter().any(|p| p.name.eq_ignore_ascii_case("com.docker.backend.exe"));
    if running {
        return format!("{head}Docker Desktop is open but does not answer: it may be starting.\n");
    }
    let log = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join(r"Docker\log\host\Docker Desktop.exe.log"));
    match log.and_then(|f| std::fs::read(f).ok()).and_then(|b| closed(&String::from_utf8_lossy(&b))) {
        Some(t) => format!("{head}It is closed since {}, so its containers cannot be listed until it is opened.\n", hour(t)),
        None => format!("{head}It is closed, or not installed: it does not answer.\n"),
    }
}

// ---------------- who has used it ----------------

/// What is looked for in the commands.
struct Target {
    re: Regex,
    /// It is a program, which only counts where a command begins, and not a port.
    program: bool,
    /// How it may be written, to leave out at once the lines without it.
    needles: Vec<String>,
}

impl Target {
    fn new(re: &str, word: &str, program: bool) -> Target {
        let mut first = word.to_string();
        if let Some(c) = first.get_mut(..1) {
            c.make_ascii_uppercase();
        }
        Target { re: Regex::new(re).expect("valid regex"), program, needles: vec![word.to_string(), first, word.to_uppercase()] }
    }

    /// Where a command begins, and what may go before the program.
    fn program(name: &str) -> Target {
        let more = if name == "docker" { "(?:-compose| desktop)?" } else { "" };
        let before = r"(?:(?:[A-Za-z_]\w*=\S*|sudo|time|timeout\s+\S+|do|then|if|while|until|else|!|exec|nohup|npx|start|start-process(?:\s+-filepath)?|&|[^\s;|&]*\b(?:powershell|pwsh|bash|sh|cmd|wsl)(?:\.exe)?(?:\s+[-/]\S+)*)\s+)*";
        let path = r#"(?:["']?[A-Za-z]:[^"';|&\n]*?[\\/]|[^\s"';|&]*[\\/])?"#;
        Target::new(&format!(r#"(?i)(?:^|[;|&\n({{`"'])\s*{before}(["']?{path}{}{more}(?:\.exe|\.cmd|\.bat)?["']?)(?:[\s;|&)"']|$)"#, regex_lite::escape(name)), name, true)
    }

    fn port(n: u16) -> Target {
        Target::new(&format!(r#"(?i)((?:port\w*["']?[\s:=]{{1,3}}|localhost:|127\.0\.0\.1:|0\.0\.0\.0:|\s-p[\s=]*){n})\b"#), &n.to_string(), false)
    }

    fn maybe(&self, line: &str) -> bool {
        self.needles.iter().any(|n| line.contains(n.as_str()))
    }

    /// The parts of a command that use it, and whether they do it on another computer.
    fn uses(&self, command: &str) -> Option<(Vec<String>, bool)> {
        static SENT: std::sync::OnceLock<[Regex; 2]> = std::sync::OnceLock::new();
        let [ssh, shell] = SENT.get_or_init(|| [r"(?i)(?:^|[\s;|&(])ssh(?:\.exe)?\s[^;|&\n]*$", r"(?i)\s-(?:l?c|command)\s*$"].map(|r| Regex::new(r).expect("valid regex")));
        let command = without_texts(command);
        let (mut parts, mut here) = (Vec::new(), false);
        for c in self.re.captures_iter(&command) {
            let at = c.get(1)?.start();
            // Between quotes it is only a text, but for what another computer or a shell is told to run.
            let quote = quoted(&command[..at]).map(|q| &command[..q]);
            let far = quote.is_some_and(|b| ssh.is_match(b));
            // One that closes goes before something that is given to another program.
            let closed = quote.is_none() && c.get(0)?.as_str().starts_with(['"', '\'']);
            if self.program && (closed || quote.is_some_and(|b| !far && !shell.is_match(b))) {
                continue;
            }
            here |= !far;
            const ENDS: [&str; 5] = ["\n", ";", "&&", "||", " | "];
            let begin = if self.program { at } else { ENDS.iter().filter_map(|e| command[..at].rfind(e).map(|i| i + e.len())).max().unwrap_or(0) };
            let end = ENDS.iter().filter_map(|e| command[at..].find(e)).min().map_or(command.len(), |e| at + e);
            let part = one_line(&hide_secrets(&command[begin..end]), 160);
            if !parts.contains(&part) {
                parts.push(part);
            }
        }
        (!parts.is_empty()).then_some((parts, !here))
    }
}

/// Where the quotes begin in which `before` ends, if it ends inside some. What is in `$(…)` runs,
/// though it is between quotes.
fn quoted(before: &str) -> Option<usize> {
    // The quotes and parentheses that are open, with their place.
    let mut open: Vec<(char, usize)> = Vec::new();
    let mut last = ' ';
    let mut chars = before.char_indices();
    while let Some((i, c)) = chars.next() {
        let inside = open.last().map(|o| o.0);
        match (inside, c) {
            (Some('\''), '\'') | (Some('"'), '"') | (Some('('), ')') => {
                open.pop();
            }
            (Some('\''), _) => {}
            (_, '\\') if before[i + 1..].starts_with(['"', '\'', '\\', '$']) => {
                chars.next();
            }
            (_, '(') if last == '$' || inside == Some('(') => open.push((c, i)),
            (Some('"'), _) => {}
            (_, '"' | '\'') => open.push((c, i)),
            // What a comment says is not read.
            (_, '#') if last.is_whitespace() => {
                while chars.clone().next().is_some_and(|n| n.1 != '\n') {
                    chars.next();
                }
            }
            _ => {}
        }
        last = c;
    }
    open.last().filter(|o| o.0 != '(').map(|o| o.1)
}

/// A command without the files it writes: what is between `<<'EOF'` and `EOF`, or `@'` and `'@`.
fn without_texts(command: &str) -> String {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let begins = RE.get_or_init(|| Regex::new(r#"(?:^|[^<])<<-?\s*["'\\]?([A-Za-z_]\w*)"#).expect("valid regex"));
    let mut end: Option<String> = None;
    let mut out = String::with_capacity(command.len());
    for l in command.split('\n') {
        if let Some(e) = &end {
            let done = if e.ends_with('@') { l.starts_with(e.as_str()) } else { l.trim() == e };
            if done {
                end = None;
            }
            continue;
        }
        end = match l.trim_end() {
            t if t.ends_with("@'") => Some("'@".into()),
            t if t.ends_with("@\"") => Some("\"@".into()),
            t => begins.captures(t).map(|c| c[1].to_string()),
        };
        out += l;
        out.push('\n');
    }
    out
}

/// A conversation to look at.
struct Talk {
    tool: AgentTool,
    file: PathBuf,
    /// The conversation it is of: its own or, of a sub-agent, that of whoever launched it.
    id: String,
    sub: bool,
}

/// A command that uses what is looked for.
struct Use {
    at: i64,
    /// What it was for, as the agent said.
    why: String,
    parts: Vec<String>,
    /// On another computer.
    far: bool,
}

#[derive(Default)]
struct Found {
    title: String,
    dir: String,
    uses: Vec<Use>,
}

fn talks() -> Vec<Talk> {
    let mut out: Vec<Talk> = Vec::new();
    for (id, file, owner) in agents::claude_files() {
        let sub = owner.is_some();
        out.push(Talk { tool: AgentTool::Claude, file, id: owner.map_or(id, |o| o.0), sub });
    }
    for root in paths::get().codex_sessions.iter().cloned().chain(paths::in_profiles("codex/sessions")) {
        let mut list = Vec::new();
        list_files(&root, &|n| n.ends_with(".jsonl"), &mut list);
        out.extend(list.into_iter().map(|f| Talk { tool: AgentTool::Codex, id: folder_name(&f), file: f, sub: false }));
    }
    out.extend(agents::gemini_files().into_iter().map(|(id, file, _)| Talk { tool: AgentTool::Gemini, file, id, sub: false }));
    // An account may have a link to the conversations of another.
    let mut seen = HashSet::new();
    out.retain(|t| seen.insert((t.tool.name(), t.id.clone(), folder_name(&t.file))));
    out
}

/// What a line of a conversation has of what is looked for.
fn look(t: &Talk, l: &str, targets: &[Target], (from, to): (i64, i64), system: &str, f: &mut Found) {
    let maybe = targets.iter().any(|t| t.maybe(l));
    let mut add = |at: Option<i64>, why: &str, command: &str| {
        let Some(at) = at.filter(|a| (from..to).contains(a)) else { return };
        let (mut parts, mut far) = (Vec::new(), true);
        for (p, away) in targets.iter().filter_map(|t| t.uses(command)) {
            parts.extend(p);
            far &= away;
        }
        if !parts.is_empty() {
            f.uses.push(Use { at, why: one_line(&hide_secrets(why), 140), parts, far });
        }
    };
    let json = || serde_json::from_str::<Value>(l).unwrap_or_default();
    match t.tool {
        AgentTool::Claude => {
            if l.starts_with(r#"{"type":"ai-title""#) {
                f.title = json()["aiTitle"].as_str().unwrap_or("").into();
            } else if maybe && l.contains(r#""type":"tool_use""#) {
                let o = json();
                let at = o["timestamp"].as_str().and_then(iso_to_ms);
                for b in o["message"]["content"].as_array().into_iter().flatten().filter(|b| b["name"] == "Bash" || b["name"] == "PowerShell") {
                    add(at, b["input"]["description"].as_str().unwrap_or(""), b["input"]["command"].as_str().unwrap_or(""));
                }
                f.dir = o["cwd"].as_str().unwrap_or("").into();
            } else if f.title.is_empty() && !t.sub && l.contains(r#""type":"user""#) && !l.contains("\"tool_use_id\"") {
                f.title = prompt(&json()).unwrap_or("").into();
            }
        }
        AgentTool::Codex => {
            let head = l.get(..200).unwrap_or(l);
            if head.contains("\"session_meta\"") {
                f.dir = json()["payload"]["cwd"].as_str().unwrap_or("").into();
            } else if head.contains("\"item_completed\"") {
                if maybe && l.contains("\"CommandExecution\"") {
                    let o = json();
                    add(o["timestamp"].as_str().and_then(iso_to_ms), "", &agents::codex_command(&o["payload"]["item"]));
                } else if f.title.is_empty() && l.contains("\"UserMessage\"") {
                    f.title = json()["payload"]["item"]["content"].as_array().into_iter().flatten().find_map(|c| c["text"].as_str()).unwrap_or("").into();
                }
            }
        }
        AgentTool::Gemini => {
            if l.contains(r#""type":"USER_INPUT""#) {
                let o = json();
                let said = o["content"].as_str().unwrap_or("");
                if f.title.is_empty() {
                    f.title = between(said, "<USER_REQUEST>", "</USER_REQUEST>").unwrap_or(said).into();
                }
                if said.contains(system) {
                    f.dir = OWN.into();
                }
            } else if l.contains("\"tool_calls\"") && (maybe || f.dir.is_empty()) {
                let o = json();
                for c in o["tool_calls"].as_array().into_iter().flatten() {
                    let arg = |k: &str| agents::unquote(&c["args"][k]);
                    if f.dir.is_empty() {
                        let all: Vec<String> = c["args"].as_object().into_iter().flatten().map(|a| agents::unquote(a.1)).collect();
                        f.dir = agents::gemini_dir(all.iter().map(String::as_str)).unwrap_or_default();
                    }
                    if maybe && c["name"] == "run_command" {
                        add(o["created_at"].as_str().and_then(iso_to_ms), &arg("toolSummary"), &arg("CommandLine"));
                    }
                }
            }
        }
    }
}

/// The folder given to what the chat itself asked Antigravity, which does not say its own.
const OWN: &str = "?";

/// Who has used `what` in some time, by the commands of their agents. `go`: whether to go on
/// reading. "" if nobody has.
fn used(talks: &[Talk], targets: &[Target], span: (i64, i64), known: &Known, go: &(dyn Fn() -> bool + Sync)) -> (String, bool) {
    // The latest ones first: if there is no time for all, what is left is the oldest.
    let mut list: Vec<(i64, &Talk)> = talks.iter().filter_map(|t| Some((mtime_ms(&t.file)?, t))).filter(|t| t.0 >= span.0).collect();
    list.sort_by_key(|t| std::cmp::Reverse(t.0));
    let begin: String = known.system.chars().take(40).collect();
    let (next, done) = (AtomicUsize::new(0), Mutex::new(BTreeMap::<(&str, &str), Found>::new()));
    std::thread::scope(|s| {
        for _ in 0..AT_ONCE.min(list.len()) {
            s.spawn(|| {
                while let Some((_, t)) = go().then(|| list.get(next.fetch_add(1, Ordering::Relaxed))).flatten() {
                    let mut f = Found::default();
                    read_new_lines(&t.file, 0, |l| look(t, l, targets, span, &begin, &mut f));
                    let mut done = lock(&done);
                    let of = done.entry((t.tool.name(), &t.id)).or_default();
                    // What it is about is said by the conversation, not by its sub-agents.
                    if !t.sub {
                        of.title = f.title;
                    }
                    if of.dir.is_empty() || (!t.sub && !f.dir.is_empty()) {
                        of.dir = f.dir;
                    }
                    of.uses.extend(f.uses);
                }
            });
        }
    });
    let whole = next.load(Ordering::Relaxed) >= list.len();
    let done = std::mem::take(&mut *lock(&done));
    let mut all: Vec<((&str, &str), Found)> = done.into_iter().filter(|(_, f)| !f.uses.is_empty() && f.dir != OWN && !within(Path::new(&f.dir), known.own)).collect();
    for (_, f) in &mut all {
        f.uses.sort_by_key(|u| u.at);
    }
    all.sort_by_key(|(_, f)| std::cmp::Reverse(f.uses.last().map(|u| u.at)));
    let mut out = String::new();
    for ((tool, _), f) in all.iter().take(TALKS) {
        let (first, last) = (f.uses[0].at, f.uses[f.uses.len() - 1].at);
        let title = one_line(&hide_secrets(&f.title), 90);
        let place = if f.dir.is_empty() { "folder unknown".into() } else { known.place(&f.dir) };
        out += &format!("- {tool}, conversation \"{title}\", {place}: {} commands, from {} to {}. The last ones:\n", f.uses.len(), hour(first), hour(last));
        for u in f.uses.iter().rev().take(COMMANDS) {
            let what = u.parts.iter().take(3).map(String::as_str).collect::<Vec<_>>().join(" ; ");
            let why = if u.why.is_empty() { String::new() } else { format!("{}: ", u.why) };
            out += &format!("  - {} {}{why}{what}\n", hour(u.at), if u.far { "(on another computer, by ssh) " } else { "" });
        }
    }
    if all.len() > TALKS {
        out += &format!("- … and {} conversations more, before those\n", all.len() - TALKS);
    }
    (out, whole)
}

/// Who has used something: in the days it says or, if it says none, in the last ones and, when
/// that is what is wanted, further back.
fn users(ask: &Ask, free: &[u16], known: &Known, go: &(dyn Fn() -> bool + Sync)) -> String {
    let mut targets: Vec<Target> = ask.programs.iter().map(|p| Target::program(p)).chain(free.iter().map(|n| Target::port(*n))).collect();
    let mut names: Vec<String> = ask.programs.iter().cloned().chain(free.iter().map(|n| format!("the port {n}"))).collect();
    if ask.docker {
        targets.push(Target::program("docker"));
        names.push("docker".into());
    }
    if targets.is_empty() {
        targets = ask.maybe.iter().map(|p| Target::program(p)).collect();
        names.clone_from(&ask.maybe);
    }
    if targets.is_empty() {
        return String::new();
    }
    let sure = ask.maybe.is_empty();
    let (now, talks) = (now_ms(), talks());
    let begun = Instant::now();
    let go = || begun.elapsed() < READ_FOR && go();
    let day = 86_400_000;
    let tries: Vec<(i64, i64)> = match ask.days {
        Some((a, b)) => vec![(activity::start(a), activity::start(b + chrono::Duration::days(1)))],
        None if ask.who && sure => vec![(now - FIRST * day, now + day), (now - FAR * day, now - FIRST * day)],
        None => vec![(now - FIRST * day, now + day)],
    };
    let until = ask.days.filter(|d| activity::start(d.1 + chrono::Duration::days(1)) <= now).map(|d| format!(" to {}", d.1.format("%m-%d"))).unwrap_or_default();
    let (mut list, mut whole, mut from) = (String::new(), true, now);
    for span in tries {
        from = span.0;
        (list, whole) = used(&talks, &targets, span, known, &go);
        if !list.is_empty() {
            break;
        }
    }
    crate::util::log(format!("Chat: who used {} looked for in {:.1} s", names.join(", "), begun.elapsed().as_secs_f64()));
    if list.is_empty() {
        if !sure {
            return String::new();
        }
        list = "- No agent has.\n".into();
    }
    // Of the words that might be a program, the ones that are are in the commands.
    let what = if sure { names.join(", ") } else { "it".into() };
    let left = if whole { "" } else { "- There was no time to read them all: the oldest ones are missing.\n" };
    let by = "the commands the agents ran, which is all there is a record of: what the user typed in a terminal is not here";
    format!("## Who has used {}, from {}{until} ({by})\n{list}{left}", what, hour(from))
}

/// What there is of what was asked, for the agent.
pub fn told(ask: &Ask, known: &Known, go: &(dyn Fn() -> bool + Sync)) -> String {
    let all: HashMap<u32, Process> = win::processes().into_iter().map(|p| (p.pid, p)).collect();
    let mut s = String::new();
    let (mut free, mut in_docker) = (Vec::new(), false);
    if ask.ports {
        let p = ports(ask, &all, known);
        s += &p.0;
        (free, in_docker) = (p.1, p.2);
    }
    if ask.docker || in_docker {
        s += &docker(if ask.docker { &[] } else { &ask.numbers }, known);
    }
    for name in &ask.programs {
        let mut own: Vec<u32> = all.values().filter(|p| stem(&p.name) == *name).map(|p| p.pid).collect();
        own.sort_unstable();
        let list: Vec<String> = own.iter().filter_map(|p| process(*p, &all, known, false)).take(15).map(|p| format!("- {p}\n")).collect();
        s += &format!("## {name}, running right now\n{}", if list.is_empty() { "- It is not running.\n".into() } else { list.concat() });
    }
    s += &users(ask, &free, known, go);
    if s.is_empty() {
        return s;
    }
    let cut = clip(&s, MAX);
    format!(
        "<machine note=\"of this whole computer, read a moment ago; it is told as it is, whichever company is chosen and though a folder is not in the list of projects\">\n{cut}{}</machine>\n",
        if cut.len() < s.len() { "\n[…]\n" } else { "" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn d(m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, day).unwrap()
    }

    fn project(name: &str, dir: &str) -> Project {
        Project { name: name.into(), dirs: vec![dir.into()], parts: Vec::new() }
    }

    #[test]
    fn what_is_asked_of_the_computer() {
        let of = |q: &str| read(q, d(12, 23), &|w| ["node", "ffmpeg", "git"].contains(&w));
        let ask = of("quien estaba usando docker=").unwrap();
        assert!(ask.docker && ask.who && !ask.ports && ask.programs.is_empty() && ask.days.is_none());
        let ask = of("¿Quién está usando el puerto 3000?").unwrap();
        assert_eq!((ask.ports, ask.numbers.as_slice(), ask.docker), (true, &[3000][..], false));
        assert_eq!(of("qué hay en los puertos 3000 y 5173 desde hace 2 días").unwrap().numbers, [3000, 5173]);
        assert_eq!(of("no abre http://localhost:4200/admin").unwrap().numbers, [4200]);
        assert!(of("¿qué proyecto tiene un puerto abierto?").unwrap().numbers.is_empty());
        assert!(of("what servers are running?").unwrap().ports);
        assert_eq!(of("qué agente usó ffmpeg ayer").unwrap(), Ask { programs: vec!["ffmpeg".into()], who: true, days: Some((d(12, 22), d(12, 22))), ..Ask::default() });
        assert_eq!(of("who is running node").unwrap().programs, ["node"]);
        assert!(of("¿qué contenedores tengo?").unwrap().docker);
        // It may be a program: it is only told if it turns out to be.
        assert_eq!(of("quién usó wrangler"), Some(Ask { maybe: vec!["wrangler".into()], who: true, ..Ask::default() }));
        assert_eq!(of("¿quién usa el componente Button?").unwrap().maybe, ["componente", "button"]);
        for q in ["el container de la portada no se centra", "sube los cambios con git", "¿qué servidor uso para el correo?", "recuérdame llamar a Ana a las 3000"] {
            assert_eq!(of(q), None, "{q}");
        }
        let on = |q: &str| goes_on(q, "¿quién usa el puerto 3000?", d(12, 23));
        assert_eq!(on("¿y el 5173?").unwrap().numbers, [5173]);
        assert_eq!(on("¿y ayer?").unwrap(), Ask { ports: true, numbers: vec![3000], who: true, days: Some((d(12, 22), d(12, 22))), ..Ask::default() });
        assert_eq!(on("¿me puedes decir ahora qué tengo pendiente para la semana?"), None);
        assert_eq!(goes_on("¿y el 5173?", "compra leche", d(12, 23)), None);
    }

    #[test]
    fn the_part_of_a_command_that_uses_it() {
        let docker = Target::program("docker");
        let parts = |c: &str| docker.uses(c).map(|u| u.0);
        let is = |c: &str, p: &str| assert_eq!(parts(c), Some(vec![p.to_string()]), "{c}");
        is("cd /c/p/shop && docker compose up -d && echo ok", "docker compose up -d");
        is("C=$(docker ps --format x | head -1)", "docker ps --format x");
        is("MSYS_NO_PATHCONV=1 timeout 40 docker run --rm a", "docker run --rm a");
        is("until docker exec db true 2>/dev/null; do sleep 1; done", "docker exec db true 2>/dev/null");
        is(r"& 'C:\Program Files\Docker\Docker\resources\bin\docker.exe' ps", r"'C:\Program Files\Docker\Docker\resources\bin\docker.exe' ps");
        is(r#"Start-Process "C:\Program Files\Docker\Docker\Docker Desktop.exe"; sleep 5"#, r#""C:\Program Files\Docker\Docker\Docker Desktop.exe""#);
        is("wsl -e bash -c 'docker ps'", "'docker ps'");
        is(r"C:\WINDOWS\System32\WindowsPowerShell\v1.0\powershell.exe -NoProfile -Command docker ps", "docker ps");
        is("wsl docker ps", "docker ps");
        is(r#"echo "up: $(docker ps -q | wc -l)""#, "docker ps -q");
        is("# don't stop\ndocker ps", "docker ps");
        is("docker exec -e MYSQL_PWD=example1 db mysql", "docker exec -e MYSQL_PWD=[…] db mysql");
        for c in [
            "grep -E \"mysql|docker|podman\" a.yml",
            r#"grep "npm\|docker" .github/a.yml"#,
            "sed -i \"s|is('docker ps')|x|\" a.rs",
            "grep -rn docker src",
            "python \"who.py\" docker 30",
            "grep -i \"stop\" \"$L/Docker Desktop.exe.log\"",
            "cat docker/README.md",
            "git commit -m 'docker for the tests'",
            "cat > up.sh <<'EOF'\ndocker compose up\nEOF\nls",
            "$s = @'\ndocker ps\n'@\nls",
            "mydocker ps",
        ] {
            assert_eq!(parts(c), None, "{c}");
        }
        assert_eq!(docker.uses("ssh ana@host 'docker ps; docker logs web'").unwrap(), (vec!["docker ps".into(), "docker logs web'".into()], true));
        assert!(!docker.uses("ssh ana@host 'ls'; docker ps").unwrap().1);
        let port = Target::port(3000);
        assert!(["npm run dev -- --port 3000", "PORT=3000 node .", "curl http://localhost:3000/", "vite -p 3000"].iter().all(|c| port.uses(c).is_some()));
        assert_eq!(port.uses("cd a; docker run -p 127.0.0.1:3000:80 web && ls").unwrap().0, ["docker run -p 127.0.0.1:3000:80 web"]);
        assert!(["head -c 3000 a.txt", "sleep 3000", "vite --port 30001"].iter().all(|c| port.uses(c).is_none()));
    }

    #[test]
    fn who_has_used_it() {
        let dir = std::env::temp_dir().join(format!("vertice-machine-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let now = now_ms();
        let t = |ago: i64| chrono::DateTime::from_timestamp_millis(now - ago * 60_000).unwrap().to_rfc3339();
        let write = |name: &str, lines: &[Value]| {
            let f = dir.join(name);
            std::fs::write(&f, lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
            f
        };
        let claude = |ago: i64, what: &str, command: &str| json!({"cwd":r"C:\p\shop\api","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":command,"description":what}}]},"timestamp":t(ago),"type":"assistant"});
        let a = [
            json!({"type":"user","message":{"role":"user","content":"try the till, please"},"timestamp":t(70)}),
            claude(5000, "Long ago", "docker ps"),
            claude(60, "Start the test database", "docker run -d -e DB_PASS=example1 --name till db"),
            claude(50, "List", "ls docker"),
            claude(40, "Stop it", "docker stop till"),
        ];
        let sub = [claude(30, "Clean", "docker rm till")];
        let codex = [
            json!({"timestamp":t(20),"type":"session_meta","payload":{"cwd":r"C:\p\web"}}),
            json!({"timestamp":t(20),"type":"event_msg","payload":{"type":"item_completed","item":{"type":"UserMessage","content":[{"type":"text","text":"the menu"}]}}}),
            json!({"timestamp":t(10),"type":"event_msg","payload":{"type":"item_completed","item":{"type":"CommandExecution","command":["powershell.exe","-Command","docker ps"]}}}),
        ];
        let gemini = |said: &str| {
            [
                json!({"type":"USER_INPUT","created_at":t(9),"content":format!("<USER_REQUEST>{said}</USER_REQUEST>")}),
                json!({"type":"PLANNER_RESPONSE","created_at":t(8),"tool_calls":[{"name":"run_command","args":{"CommandLine":"\"docker images\"","toolSummary":"\"See the images\"","Cwd":"\"D:\\\\lib\\\\x\""}}]}),
            ]
        };
        let talk = |tool, id: &str, file, sub| Talk { tool, file, id: id.into(), sub };
        let list = [
            talk(AgentTool::Claude, "a", write("a.jsonl", &a), false),
            talk(AgentTool::Claude, "a", write("agent-1.jsonl", &sub), true),
            talk(AgentTool::Codex, "b", write("b.jsonl", &codex), false),
            talk(AgentTool::Gemini, "c", write("c.jsonl", &gemini("the photos")), false),
            talk(AgentTool::Gemini, "d", write("d.jsonl", &gemini("You are the assistant of the chat. Hi")), false),
        ];
        let projects = [project("shop", r"C:\p\shop")];
        let groups = [ChatArea { name: "Garden".into(), projects: vec![r"C:\p\shop".into()] }];
        let known = Known { projects: &projects, groups: &groups, own: Path::new(r"C:\own"), system: "You are the assistant of the chat." };
        let targets = [Target::program("docker")];
        let span = (now - 2 * 86_400_000, now + 1);
        let (s, whole) = used(&list, &targets, span, &known, &|| true);
        let lines: Vec<&str> = s.lines().collect();
        assert!(whole && lines[0].starts_with("- Antigravity, conversation \"the photos\", folder D:\\lib: 1 commands"), "{s}");
        assert!(lines[1].ends_with("See the images: docker images"), "{s}");
        assert!(lines[2].starts_with("- Codex, conversation \"the menu\", folder C:\\p\\web: 1 commands"), "{s}");
        assert!(lines[4].starts_with("- Claude Code, conversation \"try the till, please\", project shop (Garden), folder C:\\p\\shop\\api: 3 commands"), "{s}");
        assert!(lines[5].ends_with("Clean: docker rm till") && lines[7].ends_with("docker run -d -e DB_PASS=[…] --name till db"), "{s}");
        assert_eq!(lines.len(), 8, "neither the chat itself nor what is older: {s}");
        assert_eq!(used(&list, &targets, span, &known, &|| false), (String::new(), false));
        assert!(used(&list, &[Target::program("till")], span, &known, &|| true).0.is_empty(), "it is only named");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_docker_says() {
        let projects = [project("shop", r"C:\p\shop")];
        let known = Known { projects: &projects, groups: &[], own: Path::new(r"C:\own"), system: "x" };
        let list = "till-db\tpostgres:16\trunning\tUp 2 hours\t0.0.0.0:5433->5432/tcp\tC:\\p\\shop\nold\tredis\texited\tExited (0) 3 days ago\t\t\n";
        let s = containers(list, &[], &known);
        assert!(s.contains("- till-db (image postgres:16): running, Up 2 hours; ports 0.0.0.0:5433->5432/tcp; project shop, folder C:\\p\\shop\n"), "{s}");
        assert!(s.contains("- old (image redis): exited, Exited (0) 3 days ago; not from a compose file"), "{s}");
        assert_eq!(containers(list, &[5433], &known).lines().count(), 1);
        assert_eq!(containers(list, &[5432], &known), "", "that one is only inside");
        let log = "[2026-12-22T02:29:14.134110800Z][Docker Desktop.exe] backend process exited\n[2026-12-23T21:31:54.227507400Z][Docker Desktop.exe][E] backend process exited: 1\n[2026-12-23T22:00:00Z][x] other\n";
        assert_eq!(closed(log), iso_to_ms("2026-12-23T21:31:54.227Z"));
        assert_eq!(closed("nothing"), None);
    }

    #[test]
    fn whose_is_a_port() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let n = l.local_addr().unwrap().port();
        let here = std::env::current_dir().unwrap();
        let projects = [project("vertice", &here.display().to_string())];
        let known = Known { projects: &projects, groups: &[], own: Path::new(r"C:\own"), system: "x" };
        let all: HashMap<u32, Process> = win::processes().into_iter().map(|p| (p.pid, p)).collect();
        let ask = Ask { ports: true, numbers: vec![n], ..Ask::default() };
        let (s, free, _) = ports(&ask, &all, &known);
        assert!(s.contains(&format!("- {n} (only from this computer): ")) && s.contains(&format!("(process {}), project vertice, folder ", std::process::id())), "{s}");
        assert!(s.contains(", since ") && s.contains("Command: ") && free.is_empty(), "{s}");
        drop(l);
        assert_eq!(ports(&ask, &all, &known).1, [n], "nobody has it now");
        assert!(win::process_since(std::process::id()).is_some_and(|t| (now_ms() - t).abs() < 3_600_000));
        assert_eq!(win::process_place(4), None, "the one of Windows itself");
    }

    #[test]
    fn a_program_that_takes_too_long_is_left() {
        let begun = Instant::now();
        assert_eq!(output(Command::new("ping").args(["-n", "20", "127.0.0.1"]), Duration::from_millis(200)), None);
        assert!(begun.elapsed() < Duration::from_secs(5));
        assert!(output(Command::new("cmd").args(["/c", "echo hi"]), Duration::from_secs(10)).is_some_and(|s| s.trim() == "hi"));
        assert_eq!(output(&mut Command::new("vertice-there-is-no-such-program"), Duration::from_secs(1)), None);
    }

    /// With what this computer has. By hand: `cargo test --release real_machine -- --ignored --nocapture`,
    /// with the question in VERTICE_ASK.
    #[test]
    #[ignore = "reads the conversations of whoever runs it"]
    fn real_machine() {
        let q = std::env::var("VERTICE_ASK").unwrap_or_else(|_| "¿quién estaba usando docker?".into());
        let known = Known { projects: &[], groups: &[], own: Path::new(r"C:\own"), system: "You are the assistant behind a small chat window" };
        let begun = Instant::now();
        let ask = asked(&q, chrono::Local::now().date_naive());
        println!("{ask:?}\n{}\n{:?}", ask.as_ref().map(|a| told(a, &known, &|| true)).unwrap_or_default(), begun.elapsed());
    }
}
