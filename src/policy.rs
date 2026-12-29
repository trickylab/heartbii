use crate::types::{Battery, Config, Decision, Mode, Snapshot};

pub fn decide(cfg: &Config, snap: &Snapshot) -> Decision {
    let (awake, status) = if cfg.mode == Mode::Off {
        (false, "Off".to_owned())
    } else if snap.thermal.is_some_and(|level| level >= 2) {
        (false, "Sleep allowed: Mac is hot".to_owned())
    } else if let Some(p) = low_battery(cfg, snap) {
        (false, format!("Sleep allowed: battery at {p}%"))
    } else {
        match cfg.mode {
            Mode::Off => unreachable!(),
            Mode::Always => (true, "Awake: always on".to_owned()),
            Mode::Agents => {
                let limit = cfg.idle_minutes.saturating_mul(60);
                let working = cfg
                    .agent
                    .iter()
                    .zip(&snap.agents)
                    .filter(|(agent, state)| {
                        agent.enabled && state.idle_secs.is_some_and(|s| s < limit)
                    })
                    .min_by_key(|(_, state)| state.idle_secs.unwrap());
                match working {
                    Some((agent, state)) => {
                        let seconds = state.idle_secs.unwrap();
                        let age = if seconds < 60 {
                            format!("{seconds}s")
                        } else {
                            format!("{}m", seconds / 60)
                        };
                        (true, format!("Awake: {} working, {age} ago", agent.name))
                    }
                    None => (false, "Sleep allowed: agents idle".to_owned()),
                }
            }
        }
    };

    // A failed reading must not look like a safe one: the hold stays, and the menu says so.
    let unread = match (snap.battery == Battery::Unknown, snap.thermal.is_none()) {
        _ if !awake => "",
        (true, true) => " (battery and heat level unknown)",
        (true, false) => " (battery level unknown)",
        (false, true) => " (heat level unknown)",
        (false, false) => "",
    };

    Decision {
        awake,
        lid: cfg.lid && awake,
        display: cfg.display && awake,
        status: status + unread,
    }
}

/// The charge in percent, when the Mac runs on battery at or below the floor.
fn low_battery(cfg: &Config, snap: &Snapshot) -> Option<u8> {
    match snap.battery {
        Battery::Discharging(p) if p <= cfg.battery_floor => Some(p),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::decide;
    use crate::types::{AgentCfg, AgentState, Battery, Config, Mode, Snapshot};

    fn config(
        mode: Mode,
        idle_minutes: u64,
        battery_floor: u8,
        agents: Vec<(&str, bool)>,
    ) -> Config {
        Config {
            mode,
            lid: false,
            display: false,
            idle_minutes,
            battery_floor,
            agent: agents
                .into_iter()
                .map(|(name, enabled)| AgentCfg {
                    name: name.to_owned(),
                    watch: Vec::new(),
                    process: None,
                    enabled,
                })
                .collect(),
        }
    }

    fn snapshot(idle_secs: &[Option<u64>], battery: Option<u8>, thermal: u8) -> Snapshot {
        Snapshot {
            agents: idle_secs
                .iter()
                .map(|idle_secs| AgentState {
                    idle_secs: *idle_secs,
                    ..AgentState::default()
                })
                .collect(),
            battery: battery.map_or(Battery::Plugged, Battery::Discharging),
            thermal: Some(thermal),
        }
    }

    #[test]
    fn unread_battery_or_heat_keeps_the_hold_and_says_so() {
        let cfg = config(Mode::Always, 5, 20, vec![]);
        let read = |battery, thermal| {
            decide(
                &cfg,
                &Snapshot {
                    agents: vec![],
                    battery,
                    thermal,
                },
            )
        };
        assert_eq!(read(Battery::Plugged, Some(0)).status, "Awake: always on");
        let d = read(Battery::Unknown, Some(0));
        assert!(d.awake);
        assert_eq!(d.status, "Awake: always on (battery level unknown)");
        assert_eq!(
            read(Battery::Plugged, None).status,
            "Awake: always on (heat level unknown)"
        );
        assert_eq!(
            read(Battery::Unknown, None).status,
            "Awake: always on (battery and heat level unknown)"
        );
    }

    #[test]
    fn unread_levels_are_not_mentioned_while_sleep_is_allowed() {
        let cfg = config(Mode::Agents, 5, 20, vec![("opencode", true)]);
        let snap = Snapshot {
            agents: vec![AgentState::default()],
            battery: Battery::Unknown,
            thermal: None,
        };
        assert_eq!(decide(&cfg, &snap).status, "Sleep allowed: agents idle");
    }

    #[test]
    fn off_overrides_working_agent() {
        let d = decide(
            &config(Mode::Off, 5, 20, vec![("opencode", true)]),
            &snapshot(&[Some(0)], None, 0),
        );
        assert!(!d.awake);
        assert_eq!(d.status, "Off");
    }

    #[test]
    fn battery_floor_blocks_at_and_below_floor_only() {
        let cfg = config(Mode::Always, 5, 20, vec![]);
        assert!(!decide(&cfg, &snapshot(&[], Some(20), 0)).awake);
        assert!(decide(&cfg, &snapshot(&[], Some(21), 0)).awake);
        assert!(decide(&cfg, &snapshot(&[], None, 0)).awake);
    }

    #[test]
    fn thermal_limit_blocks_at_two() {
        let cfg = config(Mode::Always, 5, 20, vec![]);
        assert!(decide(&cfg, &snapshot(&[], None, 1)).awake);
        assert!(!decide(&cfg, &snapshot(&[], None, 2)).awake);
    }

    #[test]
    fn heat_and_battery_override_agents_mode() {
        let cfg = config(Mode::Agents, 5, 20, vec![("opencode", true)]);
        assert!(!decide(&cfg, &snapshot(&[Some(0)], Some(20), 0)).awake);
        assert!(!decide(&cfg, &snapshot(&[Some(0)], None, 2)).awake);
    }

    #[test]
    fn idle_limit_is_strict() {
        let cfg = config(Mode::Agents, 5, 20, vec![("opencode", true)]);
        assert!(decide(&cfg, &snapshot(&[Some(299)], None, 0)).awake);
        assert!(!decide(&cfg, &snapshot(&[Some(300)], None, 0)).awake);
    }

    #[test]
    fn disabled_agent_does_not_hold_awake() {
        let d = decide(
            &config(Mode::Agents, 5, 20, vec![("opencode", false)]),
            &snapshot(&[Some(0)], None, 0),
        );
        assert!(!d.awake);
    }

    #[test]
    fn no_agent_measurements_allow_sleep() {
        let d = decide(
            &config(Mode::Agents, 5, 20, vec![("opencode", true)]),
            &snapshot(&[None], None, 0),
        );
        assert!(!d.awake);
        assert_eq!(d.status, "Sleep allowed: agents idle");
    }

    #[test]
    fn status_names_least_idle_enabled_agent_and_formats_age() {
        let cfg = config(
            Mode::Agents,
            5,
            20,
            vec![("claude", true), ("opencode", true)],
        );
        let d = decide(&cfg, &snapshot(&[Some(30), Some(12)], None, 0));
        assert_eq!(d.status, "Awake: opencode working, 12s ago");
        let d = decide(&cfg, &snapshot(&[Some(125), Some(140)], None, 0));
        assert_eq!(d.status, "Awake: claude working, 2m ago");
    }

    #[test]
    fn lid_and_display_require_config_and_awake() {
        let mut cfg = config(Mode::Always, 5, 20, vec![]);
        cfg.lid = true;
        assert!(decide(&cfg, &snapshot(&[], None, 0)).lid);
        assert!(!decide(&cfg, &snapshot(&[], None, 2)).lid);
        cfg.display = true;
        assert!(decide(&cfg, &snapshot(&[], None, 0)).display);
        cfg.lid = false;
        assert!(!decide(&cfg, &snapshot(&[], None, 0)).lid);
    }

    #[test]
    fn shorter_snapshot_agent_list_does_not_panic() {
        let d = decide(
            &config(
                Mode::Agents,
                5,
                20,
                vec![("opencode", true), ("claude", true)],
            ),
            &snapshot(&[Some(1)], None, 0),
        );
        assert!(d.awake);
    }
}
