//! The panel under the menu bar icon.

use super::*;
use crate::types::{AgentState, Battery, Config};

const W: f64 = 340.0;
const ROW: f64 = 28.0;
/// More agents than this would make the panel taller than a small screen.
const MOST: usize = 8;

/// What the panel shows.
pub struct View<'a> {
    pub cfg: &'a Config,
    pub snap: &'a Snapshot,
    pub awake: bool,
    pub status: &'a str,
    /// Settings that could not be read or saved.
    pub error: Option<&'a str>,
}

struct Row {
    index: usize,
    dot: Retained<NSBox>,
    state: Retained<NSTextField>,
    switch: Retained<NSSwitch>,
}

pub struct Panel {
    popover: Retained<NSPopover>,
    card: Retained<NSBox>,
    pulse: Retained<Pulse>,
    head: Retained<NSTextField>,
    reason: Retained<NSTextField>,
    error: Retained<NSTextField>,
    mode: Retained<NSSegmentedControl>,
    rows: Vec<Row>,
    lid: Retained<NSSwitch>,
    display: Retained<NSSwitch>,
    idle: Retained<NSTextField>,
    floor: Retained<NSTextField>,
    foot: Retained<NSTextField>,
}

impl Panel {
    /// Builds the panel and opens it under `button`.
    pub fn open(view: &View, button: &NSView, target: &Target, mtm: MainThreadMarker) -> Panel {
        let cfg = view.cfg;
        let page = Page::new(W, 100.0, target, mtm);
        let right = W - 16.0;
        let mut y = 14.0;

        let card = page.fill(rect(12.0, y, W - 24.0, 68.0), 12.0, &NSColor::clearColor());
        let pulse = page.pulse(rect(24.0, y + 14.0, 48.0, 40.0));
        let head = page.title("", 84.0, y + 14.0, W - 108.0, 20.0, 14.0);
        let reason = page.note("", 84.0, y + 35.0, W - 108.0, 18.0, false);
        y += 80.0;

        // The label keeps its place, so an error can appear while the panel is open.
        let error = page.note("", 16.0, y, W - 32.0, 16.0, false);
        error.setTextColor(Some(&NSColor::systemOrangeColor()));
        if view.error.is_some() {
            y += 24.0;
        }

        let names = MODES.map(|(_, name)| name);
        let mode = page.segments(&names, 0, MODE, "Mode", rect(12.0, y, W - 24.0, 28.0));
        y += 42.0;

        page.title("Agents", 16.0, y, 120.0, 22.0, 13.0);
        page.button("Edit…", EDIT, rect(W - 74.0, y, 62.0, 22.0), true);
        y += 28.0;
        let limit = cfg.idle_minutes.saturating_mul(60);
        let mut found: Vec<usize> = (0..cfg.agent.len())
            .filter(|i| crate::probe::on_this_mac(&cfg.agent[*i]))
            .collect();
        found.sort_by_key(|i| {
            let idle = view
                .snap
                .agents
                .get(*i)
                .and_then(|a| a.idle_secs)
                .unwrap_or(u64::MAX);
            (
                !cfg.agent[*i].enabled,
                idle >= limit,
                cfg.agent[*i].name.to_lowercase(),
            )
        });
        let more = found.len().saturating_sub(MOST);
        found.truncate(MOST);
        let mut rows = Vec::new();
        for index in found {
            let agent = &cfg.agent[index];
            let switch = page.switch(
                &agent.name,
                agent.enabled,
                AGENT + index as isize,
                right,
                y,
                ROW,
            );
            rows.push(Row {
                index,
                dot: page.dot(18.0, y, ROW),
                state: page.note("", 170.0, y, 108.0, ROW, true),
                switch,
            });
            page.text(&agent.name, 34.0, y, 134.0, ROW, 13.0);
            y += ROW;
        }
        if rows.is_empty() || more > 0 {
            let text = if more > 0 {
                format!("{more} more in Edit")
            } else {
                "No known agent found. Add one in Edit.".into()
            };
            page.note(&text, 34.0, y, W - 60.0, ROW, false);
            y += ROW;
        }

        y += 8.0;
        page.line(16.0, y, W - 32.0);
        y += 9.0;
        let mut option = |name: &str, on: bool, tag: isize| {
            page.text(name, 16.0, y, 240.0, ROW, 13.0);
            let switch = page.switch(name, on, tag, right, y, ROW);
            y += ROW;
            switch
        };
        let lid = option("Stay awake with lid closed", cfg.lid, LID);
        let display = option("Keep display on", cfg.display, DISPLAY);

        y += 8.0;
        page.line(16.0, y, W - 32.0);
        y += 9.0;
        let mut limit = |name: &str, value: f64, range: (f64, f64), tag: isize| {
            page.text(name, 16.0, y, 130.0, ROW, 13.0);
            page.slider(name, value, range, tag, rect(150.0, y, 118.0, ROW));
            let text = page.note("", 272.0, y, right - 272.0, ROW, true);
            y += ROW;
            text
        };
        let idle = limit("Idle after", cfg.idle_minutes as f64, (1.0, 30.0), IDLE);
        let floor = limit(
            "Release at battery",
            cfg.battery_floor as f64,
            (0.0, 50.0),
            FLOOR,
        );

        y += 8.0;
        page.line(16.0, y, W - 32.0);
        y += 10.0;
        let foot = page.note("", 16.0, y, 220.0, 22.0, false);
        page.button("Quit", QUIT, rect(W - 70.0, y, 58.0, 22.0), true);
        y += 34.0;

        let size = NSSize::new(W, y);
        page.view.setFrameSize(size);
        let controller = NSViewController::new(mtm);
        controller.setView(&page.view);
        let popover = NSPopover::new(mtm);
        popover.setBehavior(NSPopoverBehavior::Transient);
        popover.setContentViewController(Some(&controller));
        popover.setContentSize(size);
        popover.setDelegate(Some(objc2::runtime::ProtocolObject::from_ref(target)));

        let panel = Panel {
            popover,
            card,
            pulse,
            head,
            reason,
            error,
            mode,
            rows,
            lid,
            display,
            idle,
            floor,
            foot,
        };
        panel.update(view);
        // An inactive app draws its switches gray, as if they were off.
        #[allow(deprecated)]
        NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
        panel.popover.showRelativeToRect_ofView_preferredEdge(
            button.bounds(),
            button,
            objc2_foundation::NSRectEdge::NSMinYEdge,
        );
        if let Some(window) = page.view.window() {
            window.makeKeyWindow();
            // No focus ring on the first control before the user presses Tab.
            window.makeFirstResponder(None);
        }
        panel
    }

    #[cfg(debug_assertions)]
    pub fn shot(&self, path: &str) {
        if let Some(view) = self.popover.contentViewController().map(|c| c.view()) {
            shot(&view, path);
        }
    }

    pub fn close(&self) {
        self.popover.close();
    }

    pub fn update(&self, view: &View) {
        let cfg = view.cfg;
        let (look, head, reason) = card(cfg.mode, view.awake, view.status);
        let color = match look {
            Look::Awake => NSColor::systemRedColor(),
            Look::Rest => NSColor::secondaryLabelColor(),
            Look::Problem => NSColor::systemOrangeColor(),
        };
        let strength = if look == Look::Rest { 0.12 } else { 0.16 };
        self.card
            .setFillColor(&color.colorWithAlphaComponent(strength));
        self.pulse.set(look == Look::Awake, color);
        set_text(&self.head, head);
        set_text(&self.reason, &reason);
        self.reason.setToolTip(Some(&NSString::from_str(&reason)));
        let error = view.error.unwrap_or_default();
        set_text(&self.error, error.lines().next().unwrap_or_default());
        self.error.setToolTip(Some(&NSString::from_str(error)));

        let picked = MODES
            .iter()
            .position(|(mode, _)| *mode == cfg.mode)
            .unwrap_or(0);
        self.mode.setSelectedSegment(picked as isize);
        for row in &self.rows {
            let (Some(agent), state) = (cfg.agent.get(row.index), view.snap.agents.get(row.index))
            else {
                continue;
            };
            let (busy, text) = activity(agent.enabled, state, cfg.idle_minutes);
            set_text(&row.state, &text);
            row.dot.setFillColor(&dot_color(busy));
            set_on(&row.switch, agent.enabled);
        }
        set_on(&self.lid, cfg.lid);
        set_on(&self.display, cfg.display);
        set_text(&self.idle, &format!("{} min", cfg.idle_minutes));
        set_text(&self.floor, &format!("{}%", cfg.battery_floor));
        set_text(&self.foot, &power(view.snap));
    }
}

pub fn dot_color(busy: bool) -> Retained<NSColor> {
    if busy {
        NSColor::systemGreenColor()
    } else {
        NSColor::tertiaryLabelColor()
    }
}

#[derive(Debug, PartialEq, Clone, Copy)]
enum Look {
    Awake,
    Rest,
    Problem,
}

/// The status card: look, headline and reason, from the status line of the menu.
fn card(mode: Mode, awake: bool, status: &str) -> (Look, &'static str, String) {
    let reason = |prefix: &str| {
        let text = status.strip_prefix(prefix).unwrap_or(status);
        // An agent name keeps its own spelling.
        if awake && mode == Mode::Agents {
            return text.to_string();
        }
        let mut chars = text.chars();
        chars
            .next()
            .map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
    };
    if status.starts_with("Problem: ") {
        (
            Look::Problem,
            "Not holding your Mac awake",
            reason("Problem: "),
        )
    } else if awake {
        (Look::Awake, "Keeping your Mac awake", reason("Awake: "))
    } else if mode == Mode::Off {
        (
            Look::Rest,
            "heartbii is off",
            "Your Mac sleeps as usual".into(),
        )
    } else {
        (Look::Rest, "Your Mac may sleep", reason("Sleep allowed: "))
    }
}

/// Whether an agent is working, and the text for it.
pub fn activity(enabled: bool, state: Option<&AgentState>, idle_minutes: u64) -> (bool, String) {
    let idle = state.and_then(|s| s.idle_secs);
    let count = |n: u64, unit: &str| format!("Idle {n} {unit}{}", if n == 1 { "" } else { "s" });
    match idle {
        _ if !enabled => (false, "Off".into()),
        Some(s) if s < idle_minutes.saturating_mul(60) => (true, "Working".into()),
        Some(s) if s < 3600 => (false, format!("Idle {} min", s / 60)),
        Some(s) if s < 86400 => (false, count(s / 3600, "hour")),
        Some(s) => (false, count(s / 86400, "day")),
        None => (false, "No activity".into()),
    }
}

fn power(snap: &Snapshot) -> String {
    let battery = match snap.battery {
        Battery::Plugged => "On charger".into(),
        Battery::Discharging(p) => format!("Battery {p}%"),
        Battery::Unknown => "Battery unknown".into(),
    };
    let heat = match snap.thermal {
        Some(0) => "normal heat",
        Some(1) => "warm",
        Some(_) => "hot",
        None => "heat unknown",
    };
    format!("{battery}, {heat}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_follows_the_status_line() {
        let look = |mode, awake, status| {
            let (look, _, reason) = card(mode, awake, status);
            (look, reason)
        };
        assert_eq!(
            look(Mode::Agents, true, "Awake: pi working, 3s ago"),
            (Look::Awake, "pi working, 3s ago".into())
        );
        assert_eq!(
            look(Mode::Always, true, "Awake: always on"),
            (Look::Awake, "Always on".into())
        );
        assert_eq!(
            look(Mode::Agents, false, "Sleep allowed: agents idle"),
            (Look::Rest, "Agents idle".into())
        );
        assert_eq!(
            look(Mode::Always, false, "Problem: lid flag refused"),
            (Look::Problem, "Lid flag refused".into())
        );
        assert_eq!(card(Mode::Off, false, "Off").1, "heartbii is off");
    }

    #[test]
    fn activity_text() {
        let text = |enabled, idle_secs| {
            activity(
                enabled,
                Some(&AgentState {
                    idle_secs,
                    ..Default::default()
                }),
                5,
            )
        };
        assert_eq!(text(true, Some(299)), (true, "Working".into()));
        assert_eq!(text(true, Some(300)), (false, "Idle 5 min".into()));
        assert_eq!(text(true, Some(3600)), (false, "Idle 1 hour".into()));
        assert_eq!(text(true, Some(6 * 86400)), (false, "Idle 6 days".into()));
        assert_eq!(text(false, Some(0)), (false, "Off".into()));
        assert_eq!(text(true, None), (false, "No activity".into()));
    }
}
