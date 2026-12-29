use crate::hold::Hold;
use crate::icon;
use crate::lid;
use crate::policy;
use crate::probe::Prober;
use crate::types::{Config, Decision, Snapshot};
use crate::ui::agents::{Agents, List, Outcome};
use crate::ui::panel::{Panel, View};
use crate::ui::{Msg, Target, MODES};
use objc2::MainThreadMarker;
use std::process::Command;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
use tray_icon::menu::accelerator::{Accelerator, Code, Modifiers};
use tray_icon::menu::{
    CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
};
use tray_icon::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

/// A request for one look at the agents.
struct Look {
    cfg: Config,
    /// Version of the agent list in `cfg`.
    version: u64,
    /// Look at every agent, for an open window.
    all: bool,
}

/// Looks at the agents on a thread of its own: one look takes long enough to make a slider stutter.
fn start_looking(proxy: EventLoopProxy<Msg>) -> mpsc::Sender<Look> {
    let (sender, receiver) = mpsc::channel::<Look>();
    std::thread::spawn(move || {
        let mut prober = Prober::new();
        while let Ok(mut look) = receiver.recv() {
            // Only the newest request matters.
            while let Ok(newer) = receiver.try_recv() {
                look = newer;
            }
            let snap = if look.all {
                prober.snapshot_all(&look.cfg)
            } else {
                prober.snapshot(&look.cfg)
            };
            if proxy.send_event(Msg::Seen(look.version, snap)).is_err() {
                return;
            }
        }
    });
    sender
}

pub fn run(mut cfg: Config, mut error: Option<String>) -> ! {
    let mut event_loop = EventLoopBuilder::<Msg>::with_user_event().build();
    event_loop.set_activation_policy(ActivationPolicy::Accessory);
    let proxy = event_loop.create_proxy();
    let shared = Arc::new(Mutex::new(proxy.clone()));
    let send = move |msg: Msg| {
        if let Ok(proxy) = shared.lock() {
            let _ = proxy.send_event(msg);
        }
    };
    let on_menu = send.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event| on_menu(Msg::Menu(event)))));
    TrayIconEvent::set_event_handler(Some(move |event| {
        let up = MouseButtonState::Up;
        if matches!(event, TrayIconEvent::Click { button: MouseButton::Left, button_state, .. } if button_state == up)
        {
            send(Msg::Icon);
        }
    }));

    let status = MenuItem::new("Starting", false, None);
    let modes =
        MODES.map(|(mode, text)| (mode, CheckMenuItem::new(text, true, cfg.mode == mode, None)));
    let quit = MenuItem::new("Quit", true, None);
    let menu = Menu::new();
    let add = |item: &dyn IsMenuItem| {
        let _ = menu.append(item);
    };
    add(&status);
    add(&PredefinedMenuItem::separator());
    modes.iter().for_each(|(_, item)| add(item));
    add(&PredefinedMenuItem::separator());
    add(&quit);

    // Without a main menu, Cmd+C, Cmd+V and the like do nothing in a text field.
    let find = MenuItem::new("Find", true, shortcut(Code::KeyF));
    let quit_key = MenuItem::new("Quit heartbii", true, shortcut(Code::KeyQ));
    let bar = main_menu(&find, &quit_key);

    let mut guard = Command::new(std::env::current_exe().expect("own executable path"));
    guard.args(["lid", "hold"]);
    let mut hold = Some(Hold::new(guard, |on| {
        if on {
            lid::set(true)
        } else {
            lid::release()
        }
    }));

    let mtm = MainThreadMarker::new().expect("run is called on the main thread");
    let target = Target::new(proxy.clone(), mtm);
    let looks = start_looking(proxy);
    let mut tray = None;
    let mut panel: Option<Panel> = None;
    let mut panel_closed = Instant::now() - Duration::from_secs(1);
    let mut snap: Option<Snapshot> = None;
    let mut version = 0u64;
    let mut agents: Option<Agents> = None;
    let (mut awake, mut text) = (false, String::from("Starting"));
    let mut next_look = Instant::now();

    event_loop.run(move |event, _, control_flow| {
        let mut changed = false;
        match event {
            // AppKit allows a status item only once the loop runs.
            Event::NewEvents(StartCause::Init) => {
                bar.init_for_nsapp();
                match TrayIconBuilder::new()
                    .with_menu(Box::new(menu.clone()))
                    .with_menu_on_left_click(false)
                    .with_icon_templated(icon::icon(false))
                    .build()
                {
                    Ok(icon) => tray = Some(icon),
                    Err(error) => {
                        eprintln!("heartbii: menu bar item failed: {error}");
                        std::process::exit(1);
                    }
                }
                #[cfg(debug_assertions)]
                if std::env::var_os("HEARTBII_OPEN").is_some() {
                    next_look = Instant::now() + Duration::from_millis(800);
                }
            }
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {}
            Event::UserEvent(msg) => match msg {
                Msg::Seen(seen, new) if seen == version => {
                    #[cfg(debug_assertions)]
                    if snap.is_none() && std::env::var_os("HEARTBII_OPEN").is_some() {
                        let _ = target_proxy(&target).send_event(
                            if std::env::var("HEARTBII_OPEN").as_deref() == Ok("agents") {
                                Msg::Edit
                            } else {
                                Msg::Icon
                            },
                        );
                    }
                    snap = Some(new);
                }
                Msg::Seen(..) => next_look = Instant::now(),
                Msg::Menu(click) if click.id() == find.id() => {
                    if let Some(open) = &agents {
                        open.find();
                    }
                }
                Msg::Menu(click) if click.id() == quit.id() || click.id() == quit_key.id() => {
                    // Dropping the hold stops caffeinate and lets the guard clear the lid flag.
                    hold.take();
                    *control_flow = ControlFlow::Exit;
                    return;
                }
                Msg::Quit => {
                    hold.take();
                    *control_flow = ControlFlow::Exit;
                    return;
                }
                Msg::Menu(click) => {
                    if let Some((mode, _)) = modes.iter().find(|(_, item)| click.id() == item.id())
                    {
                        cfg.mode = *mode;
                        changed = true;
                    }
                }
                Msg::Icon => {
                    let button = tray
                        .as_ref()
                        .and_then(|t| t.ns_status_item())
                        .and_then(|item| item.button(mtm));
                    if let Some(open) = &panel {
                        open.close();
                    } else if let (Some(button), true) =
                        (button, panel_closed.elapsed() > Duration::from_millis(300))
                    {
                        // A click on the icon closes an open panel by itself, so a fresh close is not a wish to open.
                        let empty = Snapshot::default();
                        let view = View {
                            cfg: &cfg,
                            snap: snap.as_ref().unwrap_or(&empty),
                            awake,
                            status: &text,
                            error: error.as_deref(),
                        };
                        panel = Some(Panel::open(&view, &button, &target, mtm));
                        next_look = Instant::now();
                    }
                }
                Msg::PanelClosed => {
                    panel = None;
                    panel_closed = Instant::now();
                }
                Msg::Mode(mode) => {
                    changed = cfg.mode != mode;
                    cfg.mode = mode;
                }
                Msg::Lid(on) => {
                    changed = cfg.lid != on;
                    cfg.lid = on;
                }
                Msg::Display(on) => {
                    changed = cfg.display != on;
                    cfg.display = on;
                }
                Msg::Idle(minutes) => {
                    changed = cfg.idle_minutes != minutes;
                    cfg.idle_minutes = minutes;
                }
                Msg::Floor(percent) => {
                    changed = cfg.battery_floor != percent;
                    cfg.battery_floor = percent;
                }
                Msg::Agent(index, on) => {
                    if let Some(agent) = cfg.agent.get_mut(index) {
                        changed = agent.enabled != on;
                        agent.enabled = on;
                    }
                }
                Msg::Edit => {
                    if let Some(open) = &panel {
                        open.close();
                    }
                    match &agents {
                        Some(open) => open.focus(mtm),
                        None => agents = Some(Agents::open(&target, mtm)),
                    }
                    next_look = Instant::now();
                }
                Msg::List(List::Closed) => agents = None,
                Msg::List(msg) => {
                    let outcome = agents.as_mut().map(|open| open.handle(msg, &mut cfg));
                    if let Some(Outcome::Changed { removed }) = outcome {
                        // A look made with the old list no longer lines up with this one.
                        version += 1;
                        if let (Some(index), Some(snap)) = (removed, &mut snap) {
                            if index < snap.agents.len() {
                                snap.agents.remove(index);
                            }
                        }
                        changed = true;
                    }
                }
            },
            _ => return,
        }

        if changed {
            error = crate::config::save(&cfg)
                .err()
                .map(|e| format!("Settings not saved: {e}"));
            next_look = Instant::now();
        }
        if let Some(snap) = &snap {
            let decision = policy::decide(&cfg, snap);
            let problem = hold.as_mut().and_then(|hold| hold.apply(&decision).err());
            let was = awake;
            (awake, text) = shown(&decision, problem);
            status.set_text(&text);
            // A click toggles the check mark itself; the group must stay one-of-three.
            modes
                .iter()
                .for_each(|(mode, item)| item.set_checked(cfg.mode == *mode));
            if let (Some(tray), true) = (&tray, was != awake) {
                let _ = tray.set_icon_templated(Some(icon::icon(awake)));
            }
            if let Some(panel) = &panel {
                panel.update(&View {
                    cfg: &cfg,
                    snap,
                    awake,
                    status: &text,
                    error: error.as_deref(),
                });
                #[cfg(debug_assertions)]
                if let Ok(path) = std::env::var("HEARTBII_SHOT") {
                    panel.shot(&path);
                }
            }
        }
        if let Some(agents) = &mut agents {
            agents.update(&cfg, snap.as_ref(), error.as_deref());
            #[cfg(debug_assertions)]
            if let Ok(path) = std::env::var("HEARTBII_SHOT") {
                agents.shot(&path);
            }
        }
        if Instant::now() >= next_look {
            let _ = looks.send(Look {
                cfg: cfg.clone(),
                version,
                all: panel.is_some() || agents.is_some(),
            });
            next_look = Instant::now()
                + Duration::from_secs(if panel.is_some() || agents.is_some() {
                    2
                } else {
                    10
                });
        }
        *control_flow = ControlFlow::WaitUntil(next_look);
    })
}

#[cfg(debug_assertions)]
fn target_proxy(target: &Target) -> &EventLoopProxy<Msg> {
    use objc2::DefinedClass;
    target.ivars()
}

fn shortcut(key: Code) -> Option<Accelerator> {
    Some(Accelerator::new(Modifiers::META, key))
}

fn main_menu(find: &MenuItem, quit: &MenuItem) -> Menu {
    let app = Submenu::new("heartbii", true);
    let _ = app.append(quit);
    let edit = Submenu::new("Edit", true);
    let _ = edit.append_items(&[
        &PredefinedMenuItem::undo(None),
        &PredefinedMenuItem::redo(None),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::cut(None),
        &PredefinedMenuItem::copy(None),
        &PredefinedMenuItem::paste(None),
        &PredefinedMenuItem::select_all(None),
        &PredefinedMenuItem::separator(),
        find,
    ]);
    let window = Submenu::new("Window", true);
    let _ = window.append(&PredefinedMenuItem::close_window(None));
    let menu = Menu::new();
    let _ = menu.append_items(&[&app, &edit, &window]);
    menu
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
