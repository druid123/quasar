use crate::session::Session;

const MAX_URI: usize = 8192;

pub const BASH_HOOK: &str = r#"if ! declare -F __codebase_report_pwd >/dev/null; then
    __codebase_report_pwd() {
        local LC_ALL=C path=$PWD escaped='' byte char i
        for ((i = 0; i < ${#path}; i++)); do
            char=${path:i:1}
            case $char in
                [a-zA-Z0-9._~/\-]) escaped+=$char ;;
                *) printf -v byte '%%%02X' "'$char"; escaped+=$byte ;;
            esac
        done
        printf '\033]7;file://%s\007' "$escaped"
    }
    __codebase_report_session() {
        local LC_ALL=C line number command encoded='' byte i
        local load='-' memory='-' disk='-' uptime='-' rest total=0 available=0 key value
        local -i last=${__batat_history_id:-0}
        if [[ -o history ]]; then
            line=$(HISTTIMEFORMAT= builtin history 1)
            if [[ $line =~ ^[[:space:]]*([0-9]+)[[:space:]][[:space:]](.*)$ ]]; then
                number=${BASH_REMATCH[1]} command=${BASH_REMATCH[2]}
                if [[ $last != 0 && $number != "$last" && ${#command} -le 2048 ]]; then
                    for ((i = 0; i < ${#command}; i++)); do
                        printf -v byte '%02X' "'${command:i:1}"
                        encoded+=$byte
                    done
                    printf '\033]777;batat-history;%s\007' "$encoded"
                fi
                __batat_history_id=$number
            elif [[ $last == 0 ]]; then
                __batat_history_id=-1
            fi
        fi
        if (( SECONDS >= ${__batat_stats_due:-0} )); then
            if [[ -z ${__batat_stats_seen:-} ]]; then
                __batat_stats_seen=1
                __batat_stats_due=$((SECONDS + 15))
            else
                __batat_stats_due=$((SECONDS + 60))
            fi
            [[ ! -r /proc/loadavg ]] || read -r load rest </proc/loadavg
            [[ ! -r /proc/uptime ]] || read -r uptime rest </proc/uptime
            if [[ -r /proc/meminfo ]]; then
                while read -r key value rest; do
                    case $key in MemTotal:) total=$value ;; MemAvailable:) available=$value; break ;; esac
                done </proc/meminfo
            fi
            if (( total > 0 && available > 0 && available <= total )); then
                memory=$(((total - available) * 100 / total))
            fi
            if command -v timeout >/dev/null 2>&1 && command -v df >/dev/null 2>&1; then
                while read -r rest rest rest rest value rest; do
                    [[ $value =~ ^([0-9]+)%$ ]] && disk=${BASH_REMATCH[1]}
                done < <(LC_ALL=C command timeout -k 1 1 df -P -- / 2>/dev/null)
            fi
            local cpu_total='-' cpu_idle='-' user nice system idle iowait irq softirq steal
            if [[ -r /proc/stat ]] && read -r key user nice system idle iowait irq softirq steal rest </proc/stat && [[ $key == cpu ]]; then
                cpu_idle=$((idle + iowait))
                cpu_total=$((user + nice + system + cpu_idle + irq + softirq + steal))
            fi
            local host='-' ip='-'
            if [[ -n ${HOSTNAME:-} ]]; then
                host=${HOSTNAME%%.*}
            elif [[ -r /proc/sys/kernel/hostname ]]; then
                read -r host </proc/sys/kernel/hostname
                host=${host%%.*}
            fi
            if [[ -n ${SSH_CONNECTION:-} ]]; then
                read -r rest rest ip rest <<<"$SSH_CONNECTION"
            fi
            host=${host//,/}
            ip=${ip//,/}
            printf '\033]777;batat-stats;%s,%s,%s,%s,%s,%s,%s,%s\007' "$load" "$memory" "$disk" "${uptime%%.*}" "$cpu_total" "$cpu_idle" "${host:--}" "${ip:--}"
        fi
        printf '\033]777;batat-prompt;1\007'
    }
    if [[ $(declare -p PROMPT_COMMAND 2>/dev/null) == 'declare -a '* ]]; then
        PROMPT_COMMAND+=(__codebase_report_pwd __codebase_report_session)
    else
        PROMPT_COMMAND=("${PROMPT_COMMAND-}" __codebase_report_pwd __codebase_report_session)
    fi
fi"#;

pub const ZSH_HOOK: &str = r#"if ! typeset -f __codebase_report_pwd >/dev/null 2>&1; then
    __codebase_report_pwd() {
        emulate -L zsh
        local path=$PWD escaped='' byte char i
        LC_ALL=C
        for ((i = 1; i <= ${#path}; i++)); do
            char=${path[i]}
            case $char in
                [a-zA-Z0-9._~/-]) escaped+=$char ;;
                *) printf -v byte '%%%02X' "'$char"; escaped+=$byte ;;
            esac
        done
        printf '\033]7;file://%s\007' "$escaped"
    }
    autoload -Uz add-zsh-hook
    add-zsh-hook chpwd __codebase_report_pwd
    add-zsh-hook precmd __codebase_report_pwd
fi"#;

pub const FISH_HOOK: &str = r#"function __codebase_report_pwd --on-variable PWD
    set -l escaped (string escape --style=url -- $PWD | string replace -a '%2F' '/' | string replace -a '%2f' '/')
    printf '\e]7;file://%s\a' $escaped
end
__codebase_report_pwd"#;

pub fn banner_prefers_plain_shell(banner: Option<&str>) -> bool {
    let Some(banner) = banner else {
        return false;
    };
    let lower = banner.to_ascii_lowercase();
    lower.contains("openssh_for_windows")
        || lower.contains("winssh")
        || lower.contains("rosssh")
        || lower.contains("cisco")
        || lower.contains("huawei")
        || lower.contains("junos")
}

pub fn shell_command() -> String {
    let start = BASH_HOOK
        .find("__codebase_report_pwd()")
        .expect("Bash reporter");
    let end = BASH_HOOK
        .find("    if [[ $(declare -p PROMPT_COMMAND")
        .expect("Bash reporter registration");
    let reporter = format!(
        "{}; __codebase_report_pwd; __codebase_report_session",
        BASH_HOOK[start..end].trim_end()
    );
    let quote = |text: &str| format!("'{}'", text.replace("'", "'\"'\"'"));
    let motd = "if [ -r /run/motd.dynamic ]; then cat /run/motd.dynamic; elif [ -r /etc/motd ]; then cat /etc/motd; fi";
    format!("{motd}\ncase \"${{SHELL##*/}}\" in\nbash) PROMPT_COMMAND=\"${{PROMPT_COMMAND:+$PROMPT_COMMAND; }}\"{}; export PROMPT_COMMAND; exec \"$SHELL\" --login -i ;;\nfish) exec \"$SHELL\" --login --interactive --init-command {} ;;\n*) exec \"${{SHELL:-/bin/sh}}\" -il ;;\nesac", quote(&reporter), quote(FISH_HOOK))
}

pub struct Directory {
    pub profile: Session,
    parser: vte::Parser<{ MAX_URI + 8 }>,
    state: OscDirectory,
}

impl Directory {
    pub fn new(profile: Session) -> Self {
        let history_key = profile_history_key(&profile);
        let mut history = std::collections::VecDeque::new();
        if let Some(key) = history_key.as_deref() {
            for entry in load_persisted_history(key) {
                history.push_back(entry);
            }
            history.truncate(50);
        }
        Self {
            profile,
            parser: vte::Parser::default(),
            state: OscDirectory {
                history,
                history_limit: 50,
                history_key,
                ..OscDirectory::default()
            },
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.state, bytes);
    }

    pub fn prompt_revision(&self) -> u64 {
        self.state.prompt_revision
    }

    pub fn history(&self) -> &std::collections::VecDeque<String> {
        &self.state.history
    }

    pub(crate) fn record_local_history(&mut self, command: &str) {
        self.state.store_history(command);
    }

    pub fn set_history_limit(&mut self, limit: usize) {
        let previous_limit = self.state.history_limit;
        self.state.history_limit = limit;
        if limit > previous_limit {
            if let Some(key) = self.state.history_key.as_deref() {
                let mut merged = self.state.history.clone();
                for entry in load_persisted_history(key) {
                    if !merged.contains(&entry) {
                        merged.push_back(entry);
                    }
                }
                self.state.history = merged;
            }
        }
        self.state.history.truncate(limit);
    }

    pub fn clear_history(&mut self) {
        self.state.history.clear();
        if let Some(key) = self.state.history_key.as_deref() {
            save_persisted_history(key, &[]);
        }
    }

    pub fn cpu_samples(&self) -> &std::collections::VecDeque<u8> {
        &self.state.cpu_samples
    }

    pub fn cpu_sample_times(&self) -> &std::collections::VecDeque<i64> {
        &self.state.cpu_sample_times
    }

    pub fn metrics(&self) -> &Metrics {
        &self.state.metrics
    }

    pub fn path(&self) -> Option<&str> {
        self.state.path.as_deref()
    }
}

#[derive(Default)]
struct OscDirectory {
    path: Option<String>,
    pending: Option<String>,
    history: std::collections::VecDeque<String>,
    history_limit: usize,
    history_key: Option<String>,
    prompt_revision: u64,
    metrics: Metrics,
    cpu_previous: Option<(u64, u64)>,
    cpu_samples: std::collections::VecDeque<u8>,
    cpu_sample_times: std::collections::VecDeque<i64>,
}

impl vte::Perform for OscDirectory {
    fn osc_dispatch(&mut self, params: &[&[u8]], bell_terminated: bool) {
        self.pending = None;
        if let [number, kind, payload] = params {
            if *number == b"777" && bell_terminated {
                match *kind {
                    b"batat-history" => self.record_history(payload),
                    b"batat-stats" => self.record_metrics(payload),
                    b"batat-prompt" if *payload == b"1" => {
                        self.prompt_revision = self.prompt_revision.wrapping_add(1);
                    }
                    _ => {}
                }
            }
            return;
        }
        let [number, uri] = params else {
            return;
        };
        if *number != b"7" || uri.len() > MAX_URI {
            return;
        }
        if let Some(path) = file_uri_path(uri) {
            if bell_terminated {
                self.path = Some(path);
            } else {
                self.pending = Some(path);
            }
        }
    }

    fn esc_dispatch(&mut self, intermediates: &[u8], ignore: bool, byte: u8) {
        if let Some(path) = self.pending.take() {
            if intermediates.is_empty() && !ignore && byte == b'\\' {
                self.path = Some(path);
            }
        }
    }

    fn execute(&mut self, _: u8) {
        self.pending = None;
    }
    fn print(&mut self, _: char) {
        self.pending = None;
    }
    fn csi_dispatch(&mut self, _: &vte::Params, _: &[u8], _: bool, _: char) {
        self.pending = None;
    }
}

impl OscDirectory {
    fn record_metrics(&mut self, payload: &[u8]) {
        self.metrics = Metrics::parse(payload);
        let current = self.metrics.cpu_ticks;
        if let (Some((total, idle)), Some((old_total, old_idle))) = (current, self.cpu_previous) {
            if let (Some(total), Some(idle)) = (total.checked_sub(old_total), idle.checked_sub(old_idle)) {
                if total > 0 && idle <= total {
                    self.cpu_samples.push_back((((total - idle) as u128 * 100 + total as u128 / 2) / total as u128) as u8);
                    self.cpu_sample_times.push_back(chrono::Utc::now().timestamp());
                    if self.cpu_samples.len() > 60 {
                        self.cpu_samples.pop_front();
                    }
                    if self.cpu_sample_times.len() > 60 {
                        self.cpu_sample_times.pop_front();
                    }
                }
            }
        }
        self.cpu_previous = current;
    }

    fn record_history(&mut self, bytes: &[u8]) {
        if bytes.is_empty() || bytes.len() > 4096 || bytes.len() % 2 != 0 {
            return;
        }
        let decoded = bytes
            .chunks_exact(2)
            .map(|pair| {
                Some(
                    (char::from(pair[0]).to_digit(16)? as u8) << 4
                        | char::from(pair[1]).to_digit(16)? as u8,
                )
            })
            .collect::<Option<Vec<_>>>();
        let Some(command) = decoded.and_then(|bytes| String::from_utf8(bytes).ok()) else {
            return;
        };
        self.store_history(&command);
    }

    fn store_history(&mut self, command: &str) {
        if command.trim().is_empty()
            || command
                .chars()
                .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
        {
            return;
        }
        if crate::ai_security::redact_text(command) != command {
            return;
        }
        if self.history.front().is_some_and(|item| item == command) {
            return;
        }
        if let Some(existing) = self.history.iter().position(|item| item == command) {
            self.history.remove(existing);
        }
        self.history.push_front(command.to_owned());
        self.history.truncate(self.history_limit);
        if let Some(key) = self.history_key.as_deref() {
            save_persisted_history(key, &[command.to_owned()]);
        }
    }
}

const HISTORY_FILE: &str = "ssh-command-history.json";
const HISTORY_MAX_HOSTS: usize = 200;
const HISTORY_MAX_PER_HOST: usize = 500;
type History = std::collections::BTreeMap<String, Vec<String>>;

#[cfg(not(test))]
enum HistoryWrite {
    Update(String, Vec<String>),
    Flush(std::sync::mpsc::Sender<()>),
}

#[cfg(not(test))]
struct HistoryStore {
    cache: std::sync::Mutex<History>,
    writer: std::sync::mpsc::Sender<HistoryWrite>,
}

#[cfg(not(test))]
static HISTORY_STORE: std::sync::OnceLock<HistoryStore> = std::sync::OnceLock::new();

#[cfg(not(test))]
fn history_store() -> &'static HistoryStore {
    HISTORY_STORE.get_or_init(|| {
        let cache = std::sync::Mutex::new(crate::storage::load(HISTORY_FILE).unwrap_or_default());
        let (writer, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(write) = receiver.recv() {
                match write {
                    HistoryWrite::Update(key, commands) => write_history(&key, &commands),
                    HistoryWrite::Flush(done) => {
                        let _ = done.send(());
                    }
                }
            }
        });
        HistoryStore { cache, writer }
    })
}

pub(crate) fn flush_history() {
    #[cfg(not(test))]
    if let Some(store) = HISTORY_STORE.get() {
        let (done, receiver) = std::sync::mpsc::channel();
        if store.writer.send(HistoryWrite::Flush(done)).is_ok() {
            let _ = receiver.recv_timeout(std::time::Duration::from_secs(3));
        }
    }
}

fn profile_history_key(profile: &Session) -> Option<String> {
    let host = profile.host.trim();
    if host.is_empty() {
        return None;
    }
    Some(format!(
        "{}@{}:{}",
        profile.user.trim(),
        host.to_ascii_lowercase(),
        profile.port
    ))
}

fn load_persisted_history(key: &str) -> Vec<String> {
    #[cfg(not(test))]
    let map = history_store()
        .cache
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    
    map.get(key)
        .map(|items| {
            items
                .iter()
                .filter(|item| {
                    !item.trim().is_empty()
                        && item.len() <= 2048
                        && !item
                            .chars()
                            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
                })
                .take(HISTORY_MAX_PER_HOST)
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

fn save_persisted_history(key: &str, items: &[String]) {
    #[cfg(not(test))]
    {
        let store = history_store();
        let mut cache = store
            .cache
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        merge_history(&mut cache, key, items);
        let _ = store
            .writer
            .send(HistoryWrite::Update(key.to_owned(), items.to_vec()));
    }
    
}

fn write_history(key: &str, items: &[String]) {
    for _ in 0..3 {
        let (mut snapshot, result) = crate::storage::JsonSnapshot::load::<History>(HISTORY_FILE);
        let Ok(mut history) = result else { return };
        merge_history(&mut history, key, items);
        if snapshot.save(HISTORY_FILE, &history).is_ok() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

fn merge_history(map: &mut History, key: &str, items: &[String]) {
    if items.is_empty() {
        map.remove(key);
    } else {
        let mut bounded: Vec<String> = items.iter().take(HISTORY_MAX_PER_HOST).cloned().collect();
        if let Some(existing) = map.get(key) {
            for older in existing {
                if bounded.len() >= HISTORY_MAX_PER_HOST {
                    break;
                }
                if !bounded.contains(older) {
                    bounded.push(older.clone());
                }
            }
        }
        map.insert(key.to_owned(), bounded);
        while map.len() > HISTORY_MAX_HOSTS {
            let Some(other) = map.keys().find(|item| item.as_str() != key).cloned() else {
                break;
            };
            map.remove(&other);
        }
    }
}

#[derive(Default)]
pub struct Metrics {
    pub load: Option<f32>,
    pub memory: Option<u8>,
    pub disk: Option<u8>,
    pub uptime: Option<u64>,
    pub hostname: Option<String>,
    pub ip: Option<String>,
    cpu_ticks: Option<(u64, u64)>,
}

fn sanitize_host_field(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "-" || trimmed.len() > 64 {
        return None;
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b':'))
    {
        return None;
    }
    Some(trimmed.to_owned())
}

impl Metrics {
    fn parse(payload: &[u8]) -> Self {
        let Ok(text) = std::str::from_utf8(payload) else {
            return Self::default();
        };
        let values: Vec<_> = text.split(',').collect();
        let [load, memory, disk, uptime, extra @ ..] = values.as_slice() else {
            return Self::default();
        };
        let percent = |value: &str| value.parse::<u8>().ok().filter(|number| *number <= 100);
        let (cpu_ticks, hostname, ip) = match extra {
            [total, idle] => (
                total
                    .parse::<u64>()
                    .ok()
                    .zip(idle.parse::<u64>().ok())
                    .filter(|(total, idle)| total >= idle),
                None,
                None,
            ),
            [total, idle, host, ip, ..] => (
                total
                    .parse::<u64>()
                    .ok()
                    .zip(idle.parse::<u64>().ok())
                    .filter(|(total, idle)| total >= idle),
                sanitize_host_field(host),
                sanitize_host_field(ip).filter(|v| v.parse::<std::net::IpAddr>().is_ok()),
            ),
            _ => (None, None, None),
        };
        Self {
            load: load
                .parse::<f32>()
                .ok()
                .filter(|value| value.is_finite() && *value >= 0.),
            memory: percent(memory),
            disk: percent(disk),
            uptime: uptime.parse().ok(),
            hostname,
            ip,
            cpu_ticks,
        }
    }
}

fn file_uri_path(uri: &[u8]) -> Option<String> {
    let authority_and_path = uri.strip_prefix(b"file://")?;
    let start = authority_and_path.iter().position(|&byte| byte == b'/')?;
    let authority = &authority_and_path[..start];
    if !authority
        .iter()
        .all(|byte| byte.is_ascii_alphanumeric() || b".-_[]:%".contains(byte))
    {
        return None;
    }
    let mut path = Vec::new();
    let mut bytes = authority_and_path[start..].iter().copied();
    while let Some(byte) = bytes.next() {
        let byte = match byte {
            b'%' => {
                let high = char::from(bytes.next()?).to_digit(16)?;
                let low = char::from(bytes.next()?).to_digit(16)?;
                ((high << 4) | low) as u8
            }
            b'#' | b'?' => return None,
            _ => byte,
        };
        path.push(byte);
    }
    let path = String::from_utf8(path).ok()?;
    if path.starts_with("//") || path.chars().any(|c| c.is_control() || c == '\\') {
        return None;
    }
    Some(path)
}


