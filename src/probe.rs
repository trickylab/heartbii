use crate::types::{AgentCfg, AgentState, Battery, Config, Mode, Snapshot};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

struct PsRow {
    pid: u32,
    ppid: u32,
    pcpu: f64,
    /// File names of the first two words of the command line: the program, and the script it runs.
    /// The rest of a command line is dropped at once, because it can hold secrets.
    names: Vec<String>,
}

pub struct Prober {
    last_busy: HashMap<String, SystemTime>,
}

impl Prober {
    pub fn new() -> Prober {
        Prober {
            last_busy: HashMap::new(),
        }
    }

    pub fn snapshot(&mut self, cfg: &Config) -> Snapshot {
        let now = SystemTime::now();
        // An agent is looked at only when it can change the decision.
        let probed = |agent: &AgentCfg| cfg.mode == Mode::Agents && agent.enabled;
        let rows = if cfg
            .agent
            .iter()
            .any(|agent| probed(agent) && agent.process.is_some())
        {
            parse_ps(&command_output(
                "/bin/ps",
                &["-axww", "-o", "pid=,ppid=,pcpu=,args="],
            ))
        } else {
            Vec::new()
        };
        let agents = cfg
            .agent
            .iter()
            .map(|agent| {
                if probed(agent) {
                    self.agent_state(agent, &rows, now)
                } else {
                    AgentState::default()
                }
            })
            .collect();
        Snapshot {
            agents,
            battery: parse_battery(&command_output("/usr/bin/pmset", &["-g", "batt"])),
            thermal: parse_thermal(&command_output(
                "/usr/bin/notifyutil",
                &["-g", "com.apple.system.thermalpressurelevel"],
            )),
        }
    }

    /// Like `snapshot`, but looks at every agent, also the ones that cannot change the decision.
    pub fn snapshot_all(&mut self, cfg: &Config) -> Snapshot {
        let mut all = cfg.clone();
        all.mode = Mode::Agents;
        all.agent.iter_mut().for_each(|agent| agent.enabled = true);
        self.snapshot(&all)
    }

    fn agent_state(&mut self, agent: &AgentCfg, rows: &[PsRow], now: SystemTime) -> AgentState {
        let file = agent
            .watch
            .iter()
            .filter_map(|p| file_age(&expand_home(p), now))
            .min();
        let cpu = agent.process.as_deref().map(|name| {
            let (sum, count) = cpu_for(rows, name);
            if sum >= 5.0 {
                self.last_busy.insert(name.to_string(), now);
            }
            (
                sum,
                count,
                self.last_busy
                    .get(name)
                    .map(|t| now.duration_since(*t).unwrap_or_default().as_secs()),
            )
        });
        let cpu_age = cpu.as_ref().and_then(|(_, _, age)| *age);
        let (idle_secs, why) = match (file, cpu_age) {
            (Some(f), Some(c)) if f <= c => (Some(f), "file"),
            (Some(_), Some(c)) => (Some(c), "cpu"),
            (Some(f), None) => (Some(f), "file"),
            (None, Some(c)) => (Some(c), "cpu"),
            (None, None) => (None, ""),
        };
        let detail = match (file, cpu) {
            (Some(f), Some((sum, count, _))) => format!("file {f}s, cpu {sum:.1}%, {count} procs"),
            (Some(f), None) => format!("file {f}s"),
            (None, Some((sum, count, _))) => format!("cpu {sum:.1}%, {count} procs"),
            (None, None) => String::new(),
        };
        AgentState {
            idle_secs,
            why: why.into(),
            detail,
        }
    }
}

/// True when a watched path of `agent` exists, or its command is in a common install folder.
/// An app started from Finder does not get the PATH of the shell, so PATH alone is not enough.
pub fn on_this_mac(agent: &AgentCfg) -> bool {
    let folders = [
        "~/.local/bin",
        "~/.bun/bin",
        "~/.cargo/bin",
        "~/.npm-global/bin",
        "~/bin",
        "/opt/homebrew/bin",
        "/usr/local/bin",
    ];
    let path = std::env::var_os("PATH").unwrap_or_default();
    agent.watch.iter().any(|watch| expand_home(watch).exists())
        || agent.process.as_deref().is_some_and(|name| {
            folders
                .iter()
                .map(|f| expand_home(f))
                .chain(std::env::split_paths(&path))
                .any(|f| f.join(name).is_file())
        })
}

fn command_output(program: &str, args: &[&str]) -> String {
    std::process::Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

fn expand_home(path: &str) -> PathBuf {
    path.strip_prefix("~/")
        .and_then(|rest| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(rest)))
        .unwrap_or_else(|| PathBuf::from(path))
}

fn file_age(path: &Path, now: SystemTime) -> Option<u64> {
    fn visit(path: &Path, depth: u8, newest: &mut Option<SystemTime>) {
        let Ok(meta) = std::fs::symlink_metadata(path) else {
            return;
        };
        if let Ok(modified) = meta.modified() {
            *newest = Some(newest.map_or(modified, |old| old.max(modified)));
        }
        if !meta.is_dir() || meta.file_type().is_symlink() || depth >= 4 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(path) else {
            return;
        };
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            visit(&entry.path(), depth + 1, newest);
        }
    }
    let mut newest = None;
    visit(path, 0, &mut newest);
    newest.map(|time| now.duration_since(time).unwrap_or_default().as_secs())
}

fn parse_ps(text: &str) -> Vec<PsRow> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let pid = parts.next()?.parse().ok()?;
            let ppid = parts.next()?.parse().ok()?;
            let pcpu = parts.next()?.parse::<f64>().ok()?;
            if !pcpu.is_finite() {
                return None;
            }
            let mut words = parts.peekable();
            words.peek()?;
            Some(PsRow {
                pid,
                ppid,
                pcpu,
                names: argv_names(words),
            })
        })
        .collect()
}

fn argv_names<'a>(words: impl Iterator<Item = &'a str>) -> Vec<String> {
    words
        .take(2)
        .filter_map(|word| Path::new(word).file_name()?.to_str().map(String::from))
        .collect()
}

// shortcut: second-word matching can match an argument rather than a script, when to upgrade: inspect executable metadata.
fn is_root(row: &PsRow, name: &str) -> bool {
    row.names.iter().any(|n| n == name)
}

fn cpu_for(rows: &[PsRow], name: &str) -> (f64, usize) {
    let mut included = HashSet::new();
    for row in rows.iter().filter(|row| is_root(row, name)) {
        included.insert(row.pid);
    }
    loop {
        let before = included.len();
        for row in rows {
            if included.contains(&row.ppid) {
                included.insert(row.pid);
            }
        }
        if before == included.len() {
            break;
        }
    }
    rows.iter()
        .filter(|row| included.contains(&row.pid))
        .fold((0.0, 0), |(sum, n), row| (sum + row.pcpu, n + 1))
}

fn parse_battery(text: &str) -> Battery {
    let Some(source) = text.lines().next() else {
        return Battery::Unknown;
    };
    if source.contains("'AC Power'") {
        return Battery::Plugged;
    }
    if !source.contains("'Battery Power'") {
        return Battery::Unknown;
    }
    let percent = text.split('%').next().and_then(|before| {
        before
            .rsplit(|c: char| !c.is_ascii_digit())
            .next()?
            .parse()
            .ok()
    });
    percent.map_or(Battery::Unknown, Battery::Discharging)
}

fn parse_thermal(text: &str) -> Option<u8> {
    text.split_whitespace().last()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{AgentCfg, Battery, Config, Mode};
    use std::fs;
    use std::time::{Duration, UNIX_EPOCH};

    fn config(watch: Vec<String>) -> Config {
        Config {
            mode: Mode::Agents,
            lid: false,
            display: false,
            idle_minutes: 5,
            battery_floor: 20,
            agent: vec![AgentCfg {
                name: "test".into(),
                watch,
                process: None,
                enabled: true,
            }],
        }
    }

    fn temp(name: &str) -> std::path::PathBuf {
        let path =
            std::env::temp_dir().join(format!("heartbii-probe-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn an_agent_is_on_this_mac_by_path_or_by_command() {
        let dir = temp("found");
        let mut agent = config(vec![dir.to_string_lossy().into_owned()])
            .agent
            .remove(0);
        assert!(on_this_mac(&agent));
        agent.watch = vec![dir.join("absent").to_string_lossy().into_owned()];
        assert!(!on_this_mac(&agent));
        agent.process = Some("sh".into());
        assert!(on_this_mac(&agent));
        agent.process = Some("no-such-command-here".into());
        assert!(!on_this_mac(&agent));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn missing_watch_has_no_age() {
        let snap = Prober::new().snapshot(&config(vec![temp("missing")
            .join("absent")
            .to_string_lossy()
            .into_owned()]));
        assert_eq!(snap.agents[0].idle_secs, None);
    }

    #[test]
    fn future_file_age_is_zero() {
        let dir = temp("future");
        let file = dir.join("work");
        fs::write(&file, "").unwrap();
        let future = SystemTime::now() + Duration::from_secs(60);
        filetime_set(&file, future);
        assert_eq!(file_age(&file, SystemTime::now()), Some(0));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn walk_depth_and_dot_directories() {
        let root = temp("depth");
        let d4 = root.join("a/b/c/d");
        let d5 = d4.join("e");
        fs::create_dir_all(&d5).unwrap();
        let visible = d4.join("visible");
        let hidden = root.join(".hidden/work");
        fs::create_dir_all(hidden.parent().unwrap()).unwrap();
        fs::write(&visible, "").unwrap();
        fs::write(d5.join("too-deep"), "").unwrap();
        fs::write(&hidden, "").unwrap();
        let old = SystemTime::now() - Duration::from_secs(1000);
        for dir in [
            &root,
            &root.join("a"),
            &root.join("a/b"),
            &root.join("a/b/c"),
            &d4,
        ] {
            filetime_set(dir, old);
        }
        let now = SystemTime::now();
        // Only directories are in reach: the files sit at depth 5 or under a dot-directory.
        assert!(file_age(&root, now).unwrap() >= 999);
        fs::write(root.join("a/b/c/seen"), "").unwrap();
        filetime_set(&root.join("a/b/c"), old);
        assert!(file_age(&root, now).unwrap() < 5);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn ps_rows_parse_independently() {
        let rows = parse_ps(
            " 10 1 1.0 /opt/bin/opencode --foo\n11 10 3,5 bad\n12 1\n13 1 4.5 /opt/bin/pi",
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].pid, 10);
        assert_eq!(rows[1].pcpu, 4.5);
    }

    fn is_root_args(args: &str, name: &str) -> bool {
        argv_names(args.split_whitespace())
            .iter()
            .any(|n| n == name)
    }

    #[test]
    fn rows_keep_two_names_and_drop_the_rest_of_the_command_line() {
        let rows = parse_ps(
            "10 1 1.0 /opt/homebrew/opt/node/bin/node /opt/x/libexec/bin/pi --api-key SECRET",
        );
        assert_eq!(rows[0].names, ["node", "pi"]);
    }

    #[test]
    fn root_matching_rules() {
        assert!(is_root_args("/opt/homebrew/bin/opencode --foo", "opencode"));
        assert!(is_root_args(
            "/opt/homebrew/opt/node/bin/node /opt/x/libexec/bin/pi",
            "pi"
        ));
        assert!(is_root_args("/usr/bin/vim pi", "pi"));
        assert!(!is_root_args("/bin/zsh -c opencode-pty", "opencode"));
    }

    #[test]
    fn cpu_sum_includes_descendants() {
        let rows = parse_ps("1 0 1.0 /bin/opencode\n2 1 0.5 child\n3 2 4.5 grandchild");
        assert_eq!(cpu_for(&rows, "opencode"), (6.0, 3));
        let rows = parse_ps("1 0 1.0 /bin/opencode\n2 1 3.9 child");
        assert_eq!(cpu_for(&rows, "opencode").0, 4.9);
    }

    #[test]
    fn battery_is_read_from_pmset() {
        let on_battery = "Now drawing from 'Battery Power'\n -InternalBattery-0 (id=1)\t84%; discharging; 8:23 remaining present: true";
        assert_eq!(parse_battery(on_battery), Battery::Discharging(84));
        assert_eq!(
            parse_battery("Now drawing from 'AC Power'\n -InternalBattery-0 84%"),
            Battery::Plugged
        );
        assert_eq!(
            parse_battery("Now drawing from 'AC Power'"),
            Battery::Plugged
        );
    }

    #[test]
    fn unreadable_battery_is_unknown_not_plugged() {
        assert_eq!(parse_battery(""), Battery::Unknown);
        assert_eq!(parse_battery("some new format"), Battery::Unknown);
        assert_eq!(
            parse_battery("Now drawing from 'Battery Power'\n no number here"),
            Battery::Unknown
        );
    }

    #[test]
    fn thermal_is_read_and_garbage_is_unknown_not_cool() {
        assert_eq!(
            parse_thermal("com.apple.system.thermalpressurelevel 2"),
            Some(2)
        );
        assert_eq!(parse_thermal("garbage"), None);
        assert_eq!(parse_thermal(""), None);
    }

    #[test]
    fn only_ticked_agents_in_agents_mode_are_probed() {
        let dir = temp("skip");
        fs::write(dir.join("work"), "").unwrap();
        let mut cfg = config(vec![dir.to_string_lossy().into_owned()]);
        assert!(Prober::new().snapshot(&cfg).agents[0].idle_secs.is_some());
        cfg.agent[0].enabled = false;
        assert_eq!(Prober::new().snapshot(&cfg).agents[0].idle_secs, None);
        cfg.agent[0].enabled = true;
        cfg.mode = Mode::Always;
        assert_eq!(Prober::new().snapshot(&cfg).agents[0].idle_secs, None);
        let _ = fs::remove_dir_all(dir);
    }

    fn filetime_set(path: &Path, time: SystemTime) {
        use std::os::raw::{c_char, c_int, c_long};
        #[derive(Clone, Copy)]
        #[repr(C)]
        struct Timespec {
            tv_sec: c_long,
            tv_nsec: c_long,
        }
        unsafe extern "C" {
            fn utimensat(
                dirfd: c_int,
                path: *const c_char,
                times: *const Timespec,
                flags: c_int,
            ) -> c_int;
        }
        let secs = time.duration_since(UNIX_EPOCH).unwrap().as_secs() as c_long;
        let times = [Timespec {
            tv_sec: secs,
            tv_nsec: 0,
        }; 2];
        let cpath = std::ffi::CString::new(path.to_string_lossy().as_bytes()).unwrap();
        unsafe {
            utimensat(-2, cpath.as_ptr(), times.as_ptr(), 0);
        }
    }
}
