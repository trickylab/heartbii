# heartbii GUI: design and plan

Approved in conversation on 2026-12-29, from rendered mockups.

## Why

The menu closes at each click, cannot show which agent is working, cannot add or edit an agent, and forgets every choice at restart.

## Approach

Native AppKit through `objc2`, which is already in the build through `tray-icon`. The same test window (a search field and 21 switches), measured on a MacBook Pro M2:

| | Binary | Memory, window open | Crates |
| --- | --- | --- | --- |
| **AppKit (`objc2`)** | 0.6 MB | 24-26 MB | 63 |
| Slint, software renderer | 9.2 MB | 23-27 MB | 223 |
| egui | 8.0 MB | 47 MB | 169 |
| WebView (`wry`) | 0.9 MB | 58-69 MB, with 3 WebKit processes | 74 |

## What the user sees

**Panel**, on a left click on the icon:

- Status card: pulse line, headline, reason. Red while holding, gray while sleep is allowed, orange for a problem.
- Mode: Off, Always, Agents.
- Agents found on this Mac, each with its state and a switch. An Edit button opens the Agents window.
- Stay awake with lid closed, and Keep display on.
- Idle after (minutes) and Release at battery (percent).
- Battery and heat, and Quit.

**Agents window:**

- Search over agent name and process name, ignoring case. The field has the focus when the window opens. Cmd+F returns to it, Esc clears it.
- Filter: All, On this Mac, On.
- Two groups, On this Mac and Not found. Working agents come first, then by name.
- Edit form: name, files or folders to watch, process name. Save is enabled only after a change.
- A built-in agent can be edited and reset, not renamed or deleted. An agent the user added can be deleted.
- A search without a match offers to add an agent with that name.

**Right click on the icon:** status, mode, Quit.

## Rules

- Every change is saved to `~/.config/heartbii/config.toml` at once.
- The file holds only what differs from the built-in settings, so a new built-in agent appears after an update.
- A file that does not parse is never overwritten. The panel shows the error, and changes last until quit.
- The panel and the window are built when they open and released when they close. While one is open, the state refreshes every 2 seconds. Otherwise every 10 seconds, as before.
- An agent is on this Mac when one of its watched paths exists, or its command is in a common install folder.
- The awake or sleep decision, the lid guard and `heartbii status` keep their behavior.

## Not included

History charts, themes, onboarding, notifications.

## Plan

1. **Settings and agents.** `src/config.rs`, `src/default.toml`, `src/types.rs`. Overlay file, atomic save, 16 more agents. Check: unit tests for merge, diff, round trip, broken file, symlinked file.
2. **Panel.** `src/ui/panel.rs`, `src/app.rs`. Check: rendered screenshots in light and dark, each control changes the settings file, memory before and after closing.
3. **Agents window.** `src/ui/agents.rs`. Search, filter and order live in plain functions with unit tests. Check: rendered screenshots, add, edit, reset, delete.
4. **Release.** README, `strip` and LTO, bundle, install. Check: `cargo test`, clippy, size and memory against the numbers above.
