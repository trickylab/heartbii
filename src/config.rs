use crate::types::Config;
use std::path::Path;

pub fn parse(text: &str) -> Result<Config, String> {
    toml::from_str(text).map_err(|error| error.to_string())
}

pub fn load() -> (Config, Option<String>) {
    let path = std::env::var_os("HEARTBII_CONFIG")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|home| Path::new(&home).join(".config/heartbii/config.toml"))
        });
    match path {
        Some(path) => load_path(&path),
        None => (
            defaults(),
            Some("cannot determine config path: HOME is not set".into()),
        ),
    }
}

fn defaults() -> Config {
    parse(include_str!("default.toml")).expect("built-in config must be valid")
}

fn load_path(path: &Path) -> (Config, Option<String>) {
    match std::fs::read_to_string(path) {
        Ok(text) => match parse(&text) {
            Ok(config) => (config, None),
            Err(error) => (defaults(), Some(format!("{}: {}", path.display(), error))),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (defaults(), None),
        Err(error) => (defaults(), Some(format!("{}: {}", path.display(), error))),
    }
}

#[cfg(test)]
mod tests {
    use super::{defaults, load_path, parse};
    use crate::types::Mode;
    use std::fs;

    #[test]
    fn built_in_defaults_match_expected_values() {
        let config = defaults();
        assert_eq!(config.mode, Mode::Agents);
        assert!(!config.lid);
        assert!(!config.display);
        assert_eq!(config.idle_minutes, 5);
        assert_eq!(config.battery_floor, 20);
        assert_eq!(config.agent.len(), 5);
        let expected = [
            (
                "opencode",
                vec![
                    "~/.local/share/opencode/opencode.db",
                    "~/.local/share/opencode/opencode.db-wal",
                ],
                Some("opencode"),
                true,
            ),
            (
                "Claude Code",
                vec!["~/.claude/projects"],
                Some("claude"),
                true,
            ),
            ("pi", vec!["~/.pi/agent/sessions"], Some("pi"), true),
            (
                "agy",
                vec!["~/.gemini/antigravity-cli/conversations"],
                Some("agy"),
                true,
            ),
            ("Codex", vec!["~/.codex/sessions"], Some("codex"), false),
        ];
        for (agent, (name, watch, process, enabled)) in config.agent.iter().zip(expected) {
            assert_eq!(agent.name, name);
            assert_eq!(agent.watch, watch);
            assert_eq!(agent.process.as_deref(), process);
            assert_eq!(agent.enabled, enabled);
        }
    }

    #[test]
    fn rejects_non_string_mode() {
        assert!(parse(
            "mode = 1\nlid = false\ndisplay = false\nidle_minutes = 5\nbattery_floor = 20\n"
        )
        .is_err());
    }

    #[test]
    fn rejects_unknown_top_level_key() {
        assert!(parse("mode = 'agents'\nlid = false\ndisplay = false\nidle_minutes = 5\nbattery_floor = 20\nextra = true\n").is_err());
    }

    #[test]
    fn rejects_unknown_agent_key() {
        assert!(parse("mode = 'agents'\nlid = false\ndisplay = false\nidle_minutes = 5\nbattery_floor = 20\n[[agent]]\nname = 'x'\nwatch = []\nextra = true\n").is_err());
    }

    #[test]
    fn agent_defaults_process_and_enabled() {
        let config = parse("mode = 'agents'\nlid = false\ndisplay = false\nidle_minutes = 5\nbattery_floor = 20\n[[agent]]\nname = 'x'\nwatch = []\n").unwrap();
        assert_eq!(config.agent[0].process, None);
        assert!(config.agent[0].enabled);
    }

    #[test]
    fn bad_file_returns_defaults_and_error() {
        let path = std::env::temp_dir().join(format!("heartbii-bad-{}.toml", std::process::id()));
        fs::write(&path, "mode = 1").unwrap();
        let (config, error) = load_path(&path);
        assert_eq!(config, defaults());
        let error = error.expect("bad file must report an error");
        assert!(error.contains(path.to_string_lossy().as_ref()));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn missing_file_returns_defaults_without_error() {
        let path =
            std::env::temp_dir().join(format!("heartbii-missing-{}.toml", std::process::id()));
        let _ = fs::remove_file(&path);
        let (config, error) = load_path(&path);
        assert_eq!(config, defaults());
        assert_eq!(error, None);
    }
}
