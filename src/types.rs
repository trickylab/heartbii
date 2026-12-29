use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Off,
    Always,
    Agents,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentCfg {
    pub name: String,
    /// Files or directories; a leading "~/" means the home directory.
    pub watch: Vec<String>,
    #[serde(default)]
    pub process: Option<String>,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub mode: Mode,
    pub lid: bool,
    pub display: bool,
    pub idle_minutes: u64,
    pub battery_floor: u8,
    pub agent: Vec<AgentCfg>,
}

/// One per `Config.agent`, same index.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AgentState {
    /// Seconds since the agent last showed work; `None` means no sign of it at all.
    pub idle_secs: Option<u64>,
    /// "file", "cpu" or "" when `idle_secs` is `None`.
    pub why: String,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Battery {
    /// On the charger, or a Mac without a battery.
    Plugged,
    /// On battery, with the charge in percent.
    Discharging(u8),
    /// The reading failed or was not taken.
    #[default]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Snapshot {
    pub agents: Vec<AgentState>,
    pub battery: Battery,
    /// macOS thermal pressure level: 0 nominal, 1 moderate, 2 heavy, 3 trapping, 4 sleeping.
    /// `None` when the reading failed or was not taken.
    pub thermal: Option<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub awake: bool,
    pub lid: bool,
    pub display: bool,
    pub status: String,
}
