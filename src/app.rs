use crate::hold::Hold;
use crate::icon;
use crate::lid;
use crate::policy;
use crate::probe::Prober;
use crate::types::{Config, Decision, Mode};
use std::process::Command;
use std::time::{Duration, Instant};
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
use tray_icon::menu::{CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::TrayIconBuilder;

pub fn run(mut cfg: Config, cfg_err: Option<String>) -> ! {
    let mut event_loop = EventLoopBuilder::<MenuEvent>::with_user_event().build();
    event_loop.set_activation_policy(ActivationPolicy::Accessory);
    let proxy = std::sync::Mutex::new(event_loop.create_proxy());
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event| {
        if let Ok(proxy) = proxy.lock() {
            let _ = proxy.send_event(event);
        }
    })));

    let status = MenuItem::new("Starting", false, None);
    let modes = [
        (Mode::Off, "Off"),
        (Mode::Always, "Always awake"),
        (Mode::Agents, "Awake while agents work"),
    ]
    .map(|(mode, text)| (mode, CheckMenuItem::new(text, true, cfg.mode == mode, None)));
    let agents: Vec<CheckMenuItem> = cfg
        .agent
        .iter()
        .map(|agent| CheckMenuItem::new(&agent.name, true, agent.enabled, None))
        .collect();
    let lid = CheckMenuItem::new("Stay awake with lid closed", true, cfg.lid, None);
    let display = CheckMenuItem::new("Keep display on", true, cfg.display, None);
    let quit = MenuItem::new("Quit", true, None);

    let menu = Menu::new();
    let add = |item: &dyn IsMenuItem| {
        let _ = menu.append(item);
    };
    add(&status);
    if let Some(error) = &cfg_err {
        eprintln!("heartbii: config error: {error}");
        add(&MenuItem::new(
            "Config error, using defaults (see README)",
            false,
            None,
        ));
    }
    add(&PredefinedMenuItem::separator());
    add(&MenuItem::new("Mode", false, None));
    modes.iter().for_each(|(_, item)| add(item));
    add(&MenuItem::new("Agents", false, None));
    agents.iter().for_each(|item| add(item));
    add(&PredefinedMenuItem::separator());
    add(&lid);
    add(&display);
    add(&PredefinedMenuItem::separator());
    add(&quit);

    let mut guard = Command::new(std::env::current_exe().expect("own executable path"));
    guard.args(["lid", "hold"]);
    let mut hold = Some(Hold::new(guard, |on| {
        if on {
            lid::set(true)
        } else {
            lid::release()
        }
    }));
    let mut prober = Prober::new();
    let mut tray = None;
    let mut shown_awake = false;

    event_loop.run(move |event, _, control_flow| {
        match event {
            // AppKit allows a status item only once the loop runs.
            Event::NewEvents(StartCause::Init) => {
                match TrayIconBuilder::new()
                    .with_menu(Box::new(menu.clone()))
                    .with_icon_templated(icon::icon(false))
                    .build()
                {
                    Ok(icon) => tray = Some(icon),
                    Err(error) => {
                        eprintln!("heartbii: menu bar item failed: {error}");
                        std::process::exit(1);
                    }
                }
            }
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {}
            Event::UserEvent(click) => {
                if click.id() == quit.id() {
                    // Dropping the hold stops caffeinate and lets the guard clear the lid flag.
                    hold.take();
                    *control_flow = ControlFlow::Exit;
                    return;
                }
                if let Some((mode, _)) = modes.iter().find(|(_, item)| click.id() == item.id()) {
                    cfg.mode = *mode;
                }
                // A click toggles the check mark itself; the mode group must stay one-of-three.
                modes
                    .iter()
                    .for_each(|(mode, item)| item.set_checked(cfg.mode == *mode));
                for (agent, item) in cfg.agent.iter_mut().zip(&agents) {
                    agent.enabled = item.is_checked();
                }
                cfg.lid = lid.is_checked();
                cfg.display = display.is_checked();
            }
            _ => return,
        }

        let decision = policy::decide(&cfg, &prober.snapshot(&cfg));
        let problem = hold.as_mut().and_then(|hold| hold.apply(&decision).err());
        let (awake, text) = shown(&decision, problem);
        status.set_text(&text);
        if let Some(tray) = &tray {
            if shown_awake != awake {
                shown_awake = awake;
                let _ = tray.set_icon_templated(Some(icon::icon(shown_awake)));
            }
        }
        *control_flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_secs(10));
    })
}

/// What the menu shows: a hold that failed must not look like a hold.
fn shown(decision: &Decision, problem: Option<String>) -> (bool, String) {
    match problem {
        Some(problem) => (false, format!("Problem: {problem}")),
        None => (decision.awake, decision.status.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::shown;
    use crate::types::Decision;

    #[test]
    fn failed_hold_shows_the_resting_icon_and_the_problem() {
        let decision = Decision {
            awake: true,
            lid: true,
            display: false,
            status: "Awake: always on".into(),
        };
        assert_eq!(
            shown(&decision, None),
            (true, "Awake: always on".to_string())
        );
        assert_eq!(
            shown(&decision, Some("lid flag refused: x".into())),
            (false, "Problem: lid flag refused: x".to_string())
        );
    }
}
