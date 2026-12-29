use crate::types::{AgentCfg, Config, Mode};
use serde::{Deserialize, Serialize};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// The settings file: every key is optional, and a missing one keeps its built-in value.
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(skip_serializing_if = "Option::is_none")]
    mode: Option<Mode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    lid: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    display: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    idle_minutes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    battery_floor: Option<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    agent: Vec<AgentPatch>,
}

/// Changes a built-in agent, or adds one when no built-in agent has this name.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AgentPatch {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    watch: Option<Vec<String>>,
    /// "" turns the CPU rule off.
    #[serde(skip_serializing_if = "Option::is_none")]
    process: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    enabled: Option<bool>,
}

pub fn defaults() -> Config {
    toml::from_str(include_str!("default.toml")).expect("built-in config must be valid")
}

/// The built-in settings of the agent with this name.
pub fn built_in(name: &str) -> Option<AgentCfg> {
    defaults()
        .agent
        .into_iter()
        .find(|agent| agent.name == name)
}

pub fn parse(text: &str) -> Result<Config, String> {
    let file: File = toml::from_str(text).map_err(|error| error.to_string())?;
    let mut config = defaults();
    config.mode = file.mode.unwrap_or(config.mode);
    config.lid = file.lid.unwrap_or(config.lid);
    config.display = file.display.unwrap_or(config.display);
    config.idle_minutes = file.idle_minutes.unwrap_or(config.idle_minutes);
    config.battery_floor = file.battery_floor.unwrap_or(config.battery_floor);
    let mut seen: Vec<String> = Vec::new();
    for patch in file.agent {
        let key = patch.name.trim().to_lowercase();
        if key.is_empty() {
            return Err("an agent has no name".into());
        }
        if seen.contains(&key) {
            return Err(format!("agent \"{}\" is listed twice", patch.name));
        }
        seen.push(key.clone());
        let index = config
            .agent
            .iter()
            .position(|a| a.name.to_lowercase() == key);
        let index = index.unwrap_or_else(|| {
            config.agent.push(new_agent(patch.name.trim()));
            config.agent.len() - 1
        });
        let agent = &mut config.agent[index];
        if let Some(watch) = patch.watch {
            agent.watch = watch;
        }
        if let Some(process) = patch.process {
            agent.process = Some(process).filter(|p| !p.is_empty());
        }
        agent.enabled = patch.enabled.unwrap_or(agent.enabled);
    }
    Ok(config)
}

fn new_agent(name: &str) -> AgentCfg {
    AgentCfg {
        name: name.into(),
        watch: Vec::new(),
        process: None,
        enabled: true,
    }
}

/// The settings file text for `config`: only what differs from the built-in settings.
pub fn to_text(config: &Config) -> String {
    let base = defaults();
    let agent = config.agent.iter().filter_map(|agent| {
        let built_in = base.agent.iter().find(|b| b.name == agent.name);
        if built_in == Some(agent) {
            return None;
        }
        let from = built_in.cloned().unwrap_or_else(|| new_agent(&agent.name));
        Some(AgentPatch {
            name: agent.name.clone(),
            watch: (agent.watch != from.watch).then(|| agent.watch.clone()),
            process: (agent.process != from.process)
                .then(|| agent.process.clone().unwrap_or_default()),
            enabled: (agent.enabled != from.enabled).then_some(agent.enabled),
        })
    });
    let file = File {
        mode: (config.mode != base.mode).then_some(config.mode),
        lid: (config.lid != base.lid).then_some(config.lid),
        display: (config.display != base.display).then_some(config.display),
        idle_minutes: (config.idle_minutes != base.idle_minutes).then_some(config.idle_minutes),
        battery_floor: (config.battery_floor != base.battery_floor).then_some(config.battery_floor),
        agent: agent.collect(),
    };
    toml::to_string(&file).expect("settings are plain values")
}

fn path() -> Option<PathBuf> {
    std::env::var_os("HEARTBII_CONFIG")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|home| Path::new(&home).join(".config/heartbii/config.toml"))
        })
}

const NO_PATH: &str = "cannot determine config path: HOME is not set";

pub fn load() -> (Config, Option<String>) {
    match path() {
        Some(path) => load_path(&path),
        None => (defaults(), Some(NO_PATH.into())),
    }
}

pub fn save(config: &Config) -> Result<(), String> {
    save_to(&path().ok_or(NO_PATH)?, config)
}

/// Writes `config` to `path`. A file that does not parse is left alone.
fn save_to(path: &Path, config: &Config) -> Result<(), String> {
    let fail = |error: std::io::Error| format!("{}: {error}", path.display());
    match std::fs::read_to_string(path) {
        Ok(text) => {
            parse(&text).map_err(|error| format!("{}: {error}", path.display()))?;
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(fail(error)),
    }
    // Through a symlink, so that a linked dotfile stays a link.
    let target = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    std::fs::create_dir_all(target.parent().unwrap_or(Path::new("."))).map_err(fail)?;
    let text = format!(
        "# Written by heartbii. Holds only what differs from the built-in settings.\n{}",
        to_text(config)
    );
    // Write, then rename: a crash in between must not leave half a file.
    let temporary = target.with_extension("toml.new");
    std::fs::write(&temporary, text).map_err(fail)?;
    std::fs::rename(&temporary, &target).map_err(fail)
}

fn load_path(path: &Path) -> (Config, Option<String>) {
    match std::fs::read_to_string(path) {
        Ok(text) => match parse(&text) {
            Ok(config) => (config, None),
            Err(error) => (defaults(), Some(format!("{}: {}", path.display(), error))),
        },
        Err(error) if error.kind() == ErrorKind::NotFound => (defaults(), None),
        Err(error) => (defaults(), Some(format!("{}: {}", path.display(), error))),
    }
}

#[cfg(test)]
mod tests {
    use super::{defaults, load_path, parse, save_to, to_text};
    use crate::types::{AgentCfg, Config, Mode};
    use std::fs;
    use std::path::PathBuf;

    fn agent<'a>(config: &'a Config, name: &str) -> &'a AgentCfg {
        config
            .agent
            .iter()
            .find(|a| a.name == name)
            .unwrap_or_else(|| panic!("no agent {name}"))
    }

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("heartbii-config-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn built_in_settings() {
        let config = defaults();
        assert_eq!(config.mode, Mode::Agents);
        assert!(!config.lid && !config.display);
        assert_eq!((config.idle_minutes, config.battery_floor), (5, 20));
        assert_eq!(config.agent.len(), 21);
        // These two can run in the background all day, so they would keep the Mac awake for good.
        let off: Vec<&str> = config
            .agent
            .iter()
            .filter(|a| !a.enabled)
            .map(|a| a.name.as_str())
            .collect();
        assert_eq!(off, ["Hermes", "OpenClaw"]);
        assert!(config.agent.iter().all(|a| a.process.is_some()));
        assert_eq!(agent(&config, "opencode").watch.len(), 2);
        assert_eq!(
            agent(&config, "Cursor CLI").process.as_deref(),
            Some("cursor-agent")
        );
    }

    #[test]
    fn empty_file_is_the_built_in_settings() {
        assert_eq!(parse("").unwrap(), defaults());
    }

    #[test]
    fn file_changes_only_what_it_names() {
        let config = parse("lid = true\n[[agent]]\nname = 'pi'\nenabled = false\n").unwrap();
        assert!(config.lid);
        assert_eq!(config.agent.len(), defaults().agent.len());
        assert!(!agent(&config, "pi").enabled);
        assert_eq!(agent(&config, "pi").watch, agent(&defaults(), "pi").watch);
        assert_eq!(agent(&config, "opencode"), agent(&defaults(), "opencode"));
    }

    #[test]
    fn unknown_agent_name_adds_an_agent_that_is_on() {
        let config = parse("[[agent]]\nname = 'mine'\nwatch = ['~/x']\n").unwrap();
        let mine = config.agent.last().unwrap();
        assert_eq!(
            (mine.name.as_str(), mine.enabled, mine.process.as_deref()),
            ("mine", true, None)
        );
    }

    #[test]
    fn empty_process_turns_the_cpu_rule_off() {
        let config = parse("[[agent]]\nname = 'pi'\nprocess = ''\n").unwrap();
        assert_eq!(agent(&config, "pi").process, None);
    }

    #[test]
    fn rejects_wrong_types_unknown_keys_and_bad_names() {
        for text in [
            "mode = 1",
            "extra = true",
            "[[agent]]\nname = 'x'\nextra = true",
            "[[agent]]\nname = ' '",
            "[[agent]]\nname = 'x'\n[[agent]]\nname = 'X'",
        ] {
            assert!(parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn text_holds_only_the_differences() {
        assert_eq!(to_text(&defaults()).trim(), "");
        let mut config = defaults();
        config.lid = true;
        config
            .agent
            .iter_mut()
            .find(|a| a.name == "pi")
            .unwrap()
            .enabled = false;
        let text = to_text(&config);
        assert!(
            text.contains("lid = true") && text.contains("\"pi\""),
            "{text}"
        );
        assert!(
            !text.contains("opencode") && !text.contains("watch") && !text.contains("mode"),
            "{text}"
        );
    }

    #[test]
    fn text_reads_back_as_the_same_settings() {
        let mut config = defaults();
        config.mode = Mode::Always;
        config.display = true;
        config.idle_minutes = 12;
        config.battery_floor = 35;
        config.agent[0].watch = vec!["~/a \"quoted\" path".into()];
        config.agent[1].process = None;
        config.agent.push(AgentCfg {
            name: "mine".into(),
            watch: vec!["~/m".into()],
            process: None,
            enabled: false,
        });
        assert_eq!(parse(&to_text(&config)).unwrap(), config);
    }

    #[test]
    fn save_creates_the_folder_and_loads_back() {
        let path = temp("save").join("heartbii/config.toml");
        let mut config = defaults();
        config.lid = true;
        save_to(&path, &config).unwrap();
        assert_eq!(load_path(&path), (config, None));
        let left: Vec<_> = fs::read_dir(path.parent().unwrap()).unwrap().collect();
        assert_eq!(left.len(), 1, "temporary file left behind");
    }

    #[test]
    fn save_leaves_a_broken_file_alone() {
        let path = temp("broken").join("config.toml");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "mode = 1").unwrap();
        assert!(save_to(&path, &defaults()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "mode = 1");
    }

    #[test]
    fn save_writes_through_a_symlink() {
        let dir = temp("link");
        fs::create_dir_all(&dir).unwrap();
        let (real, link) = (dir.join("real.toml"), dir.join("config.toml"));
        fs::write(&real, "").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let mut config = defaults();
        config.lid = true;
        save_to(&link, &config).unwrap();
        assert!(fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        assert!(fs::read_to_string(&real).unwrap().contains("lid = true"));
    }

    #[test]
    fn bad_file_returns_defaults_and_error() {
        let path = temp("bad").join("config.toml");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "mode = 1").unwrap();
        let (config, error) = load_path(&path);
        assert_eq!(config, defaults());
        assert!(error.unwrap().contains(path.to_string_lossy().as_ref()));
    }

    #[test]
    fn missing_file_returns_defaults_without_error() {
        assert_eq!(
            load_path(&temp("missing").join("config.toml")),
            (defaults(), None)
        );
    }
}
