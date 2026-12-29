# heartbii

> Keeps your Mac awake while AI coding agents work, and lets it sleep when they stop.

Start a long agent run and walk away. heartbii is a macOS menu bar app that holds
the Mac awake while a coding agent is working, and gives sleep back when the work
ends. It can also hold the Mac awake with the lid closed. It comes with settings
for opencode, Claude Code, pi, agy and Codex, and you can add your own.

The name is a play on *heartbeat*: the icon is a pulse line, and a heartbeat is
also the signal a process sends to say that it is still alive.

<p align="center">
  <img src="docs/icon.png" alt="The heartbii menu bar icon in its two states, on a light and on a dark menu bar" width="380">
</p>
<p align="center"><em>Left: holding the Mac awake. Right: the Mac may sleep.</em></p>

## Contents

- [Why heartbii?](#why-heartbii)
- [Status](#status)
- [Requirements](#requirements)
- [Install](#install)
- [Usage](#usage)
- [Agents](#agents)
- [Configuration](#configuration)
- [Commands](#commands)
- [Lid closed](#lid-closed)
- [How it works](#how-it-works)
- [Privacy and safety](#privacy-and-safety)
- [Known limits](#known-limits)
- [Troubleshooting](#troubleshooting)
- [Uninstall](#uninstall)
- [Development](#development)

## Why heartbii?

- **It follows your agents.** A plain keep-awake tool holds the Mac awake until you switch it off. heartbii holds it only while a ticked agent shows work, and for 5 minutes after.
- **Lid closed too.** One menu item keeps the Mac awake with the lid closed, with no admin password and no helper that runs as root.
- **It gives up before the battery does.** On battery at 20% or less, or when the Mac runs hot, it lets the Mac sleep.
- **It says why.** The first line of the menu names the reason, for example `Awake: opencode working, 12s ago`.
- **It stays out of your files.** It reads file times, never file contents, and it makes no network connections.
- **It is small.** One 2 MB binary with no window and no Dock icon. It checks every 10 seconds.

## Status

heartbii is an early version, built for and tested on one Mac: a MacBook Pro (M2) with macOS 27.3.

Checked on that Mac:

- The Mac stays awake while opencode works. The hold shows up in `pmset -g assertions`.
- With **Stay awake with lid closed** on, the Mac stays awake with the lid closed on battery. This was tested for 7 seconds. With the option off, the Mac sleeps at once.
- On low battery, heartbii drops the hold. This was seen at 11%, with `Sleep allowed: battery at 11%` in the menu.
- After `kill -9`, both helper processes exit within 3 seconds.

Not checked yet:

- The Mac going to sleep by itself after the agents go idle.
- The lid closed for longer than 7 seconds, and connecting or disconnecting the charger or a display while the lid is closed.
- Detection of Claude Code, pi, agy and Codex. Their folders are a best guess from one Mac.
- The heat limit under real heat.

## Requirements

- macOS. Only 27.3 on Apple silicon has been tried.
- To build: Rust 1.92 or newer and the Xcode Command Line Tools.

## Install

There is no release and no Homebrew formula yet. Build the app from a checkout of this repository:

```sh
scripts/bundle.sh                         # builds target/heartbii.app
cp -R target/heartbii.app /Applications/
open /Applications/heartbii.app
```

The app is signed ad hoc and is not notarized, so build it on the Mac that will run it.

To update, quit heartbii from its menu and run the same three commands again.

To start it at login, open System Settings, search for "Login Items", and add `/Applications/heartbii.app`.

The commands in this README use a short name. To get it, add this line to `~/.zshrc`:

```sh
alias heartbii=/Applications/heartbii.app/Contents/MacOS/heartbii
```

## Usage

### The menu

```
  Awake: opencode working, 12s ago
  ──────────────────────────────────
  Mode
    Off
    Always awake
  ✓ Awake while agents work
  Agents
  ✓ opencode
  ✓ Claude Code
  ✓ pi
  ✓ agy
    Codex
  ──────────────────────────────────
    Stay awake with lid closed
    Keep display on
  ──────────────────────────────────
    Quit
```

- **Off**: heartbii does nothing.
- **Always awake**: the Mac does not sleep from inactivity.
- **Awake while agents work**: the Mac stays awake while a ticked agent works, and for 5 minutes after it stops.
- **Agents**: untick an agent and heartbii ignores it.
- **Stay awake with lid closed**: applies only while heartbii is holding the Mac awake. See [Lid closed](#lid-closed).
- **Keep display on**: also stops the display from sleeping. Without it, the display can turn off and lock while the Mac stays awake and the agent keeps working.

Menu choices last until you quit. To change what heartbii starts with, see [Configuration](#configuration).

### The icon

A tall heartbeat spike means heartbii is holding the Mac awake. A small resting beat means the Mac may sleep.

heartbii checks every 10 seconds and after each menu click. After you start an agent, wait for the tall spike before you close the lid.

### The first line

| First line | Meaning |
| --- | --- |
| `Awake: opencode working, 12s ago` | That agent showed work 12 seconds ago. |
| `Awake: always on` | The mode is **Always awake**. |
| `Sleep allowed: agents idle` | No ticked agent showed work in the last 5 minutes. |
| `Sleep allowed: battery at 18%` | The Mac is on battery at 20% or less. |
| `Sleep allowed: Mac is hot` | macOS reports heavy thermal pressure. |
| `Off` | The mode is **Off**. |
| `Problem: ...` | heartbii could not hold the Mac awake, or could not set or clear the lid flag. The icon shows the resting beat. Do not close the lid. |
| `... (battery level unknown)`<br>`... (heat level unknown)` | That reading failed. heartbii keeps holding the Mac awake, but that safety limit is off until the reading works again. |

A second line, `Config error, using defaults (see README)`, means the settings file could not be used. `heartbii status` prints the reason.

## Agents

| Agent | Watched files or folders | Process name | Ticked at start |
| --- | --- | --- | --- |
| opencode | `~/.local/share/opencode/opencode.db`, `~/.local/share/opencode/opencode.db-wal` | `opencode` | yes |
| Claude Code | `~/.claude/projects` | `claude` | yes |
| pi | `~/.pi/agent/sessions` | `pi` | yes |
| agy | `~/.gemini/antigravity-cli/conversations` | `agy` | yes |
| Codex | `~/.codex/sessions` | `codex` | no |

Only the opencode row has been seen to work. The other rows are a best guess.

An agent counts as working when one of these is true:

- **Files.** Something under its watched files or folders changed in the last 5 minutes. Folders are read 4 levels deep, and names that start with a dot are skipped.
- **CPU.** Its process and all the processes it started used 5% CPU or more, summed, at some check in the last 5 minutes. A process belongs to an agent when its program name, or the name of the script it runs, equals the process name.

To add a harness, see the next section.

## Configuration

heartbii reads `~/.config/heartbii/config.toml` when it starts. Without that file it uses the built-in settings in [`src/default.toml`](src/default.toml). To change a setting, copy that file and edit the copy:

```sh
mkdir -p ~/.config/heartbii
cp src/default.toml ~/.config/heartbii/config.toml
```

| Key | Default | Meaning |
| --- | --- | --- |
| `mode` | `"agents"` | The mode at start: `"off"`, `"always"` or `"agents"`. |
| `lid` | `false` | Start with **Stay awake with lid closed** ticked. |
| `display` | `false` | Start with **Keep display on** ticked. |
| `idle_minutes` | `5` | Minutes without work before an agent counts as idle. |
| `battery_floor` | `20` | On battery, let the Mac sleep at or below this percent. |

Each agent is one table:

```toml
[[agent]]
name = "My agent"                  # the name in the menu
watch = ["~/.my-agent/sessions"]   # files or folders that change while it works
process = "my-agent"               # optional: its command name, for the CPU rule
enabled = true                     # optional: ticked at start, default true
```

Rules:

- Your file replaces the built-in settings whole. Keep all five keys and every agent you want.
- A missing key, an unknown key, a wrong value, or a file without any `[[agent]]` table is an error. heartbii then starts with the built-in settings and says so in the menu.
- Restart heartbii to load a changed file.
- To read a file from another place, set `HEARTBII_CONFIG` to its path. This is for the command line: an app started from Finder or with `open` does not get the variables of your shell.

## Commands

```sh
heartbii status    # what each agent looks like right now, and the decision
heartbii lid off   # clear the lid flag by hand
```

`heartbii status` prints one line per agent, then the battery and heat readings, then the decision. A shortened example:

```
opencode     on  idle=Some(3) why=file file 3s, cpu 12.4%, 9 procs
Codex        off idle=None why= cpu 0.0%, 0 procs
battery=Discharging(55) thermal=Some(0)
Awake: opencode working, 3s ago
```

`idle` is the number of seconds since the agent last showed work, and `None` means no sign of it at all. `why` names the rule that gave that number: `file` or `cpu`. The command looks at every agent, also the ones that are not ticked.

Only one heartbii app runs at a time. A second start exits at once with `heartbii: already running`.

## Lid closed

Closing the lid forces sleep, and an ordinary keep-awake hold cannot stop it. While heartbii is holding the Mac awake and **Stay awake with lid closed** is ticked, it sets a flag in the macOS kernel that turns lid sleep off. This needs no password.

The flag has no owner: it stays set after the process that set it is gone. heartbii therefore clears it in three places:

- when you untick the option, when the hold ends, and when you quit;
- from a helper process, `heartbii lid hold`, which sets the flag again every second and clears it when heartbii is killed or crashes;
- at the next start of heartbii.

When the hold ends while the lid is closed, heartbii clears the flag and macOS is expected to put the Mac to sleep at once.

Two exceptions:

- heartbii does not clear the flag while an external display is connected. macOS sets the same flag for a docked Mac, and clearing it would put that Mac to sleep.
- `heartbii lid off` changes nothing while the app runs. Untick the option in the menu.

If the Mac still stays awake with the lid closed after heartbii is gone, run `heartbii lid off` or restart the Mac.

> [!WARNING]
> With **Always awake** and **Stay awake with lid closed**, a Mac in a closed bag can stay awake and get warm until the battery is down to 20%.

## How it works

```
every 10 seconds

  file times ────────┐
  process CPU (ps) ──┼──► probe ──► decide ──► hold
  battery, heat ─────┘                          │
                                                ├─ caffeinate -i    no idle sleep
                                                └─ lid flag + guard no lid sleep
```

The decision takes the first rule that matches:

1. The mode is **Off**: sleep is allowed.
2. macOS reports heavy thermal pressure or worse: sleep is allowed.
3. The Mac is on battery at or below `battery_floor`: sleep is allowed.
4. The mode is **Always awake**: hold.
5. The mode is **Awake while agents work**: hold while at least one ticked agent showed work in the last `idle_minutes`.

The hold is a `/usr/bin/caffeinate` child process that is tied to heartbii, so it ends when heartbii ends, also after a crash.

## Privacy and safety

- heartbii reads the modification times of the watched files and folders. It reads no file contents, except its own settings file.
- In **Awake while agents work** mode it lists the running processes with `ps` at each check. It keeps the process ids, the CPU share, the program name and the script name, and drops the rest of each command line. It stores and logs none of this.
- It makes no network connections.
- It runs as you, never as root. The only file it writes is an empty lock file, `~/Library/Application Support/heartbii/heartbii.lock`.
- The lid flag is an undocumented macOS interface. A macOS update can change or remove it.

## Known limits

- An agent that waits on a quiet command, for example `sleep` or a remote CI run, looks idle after 5 minutes.
- The CPU rule counts everything the agent started. A dev server or a busy tool that the agent left running keeps the Mac awake.
- Any change inside a watched folder counts as work, whatever made it.
- A process whose first argument has the name of an agent, for example `vim pi`, is counted as that agent.
- An agent that uses 5% CPU or more at an idle prompt never looks idle. This has not been measured.
- Menu choices are not saved. After a restart, heartbii is back at the settings file.

## Troubleshooting

**The screen went dark and locked while an agent worked.** The display slept, the Mac did not. Tick **Keep display on** if you want the screen lit.

**I picked a mode, but the icon stays on the resting beat.** Read the first line of the menu. On battery at 20% or less, heartbii lets the Mac sleep in every mode.

**The Mac slept when I closed the lid.** **Stay awake with lid closed** was not ticked, or the icon showed the resting beat. The option is off after every restart unless the settings file has `lid = true`.

**The Mac never sleeps.** Run `heartbii status` to see which agent looks busy, and by which rule. Then check what else holds the Mac awake:

```sh
pmset -g | grep ' sleep'               # names every app that prevents sleep
pmset -g assertions | grep caffeinate  # the hold that belongs to heartbii
```

**Did the Mac sleep while I was away?**

```sh
pmset -g log | grep -E "Entering Sleep|Wake from" | tail
```

**Was the lid flag set?** Each line shows a change: `0->2` is set, `2->0` is cleared. macOS writes the same flag for its own reasons. Use the full path, because zsh has a `log` command of its own.

```sh
/usr/bin/log show --last 1h --style compact --predicate 'process == "kernel" AND eventMessage CONTAINS "setClamShellSleepDisable"'
```

## Uninstall

Quit heartbii from its menu, so that it clears the lid flag. Remove it from Login Items if you added it. Then:

```sh
rm -rf /Applications/heartbii.app ~/.config/heartbii ~/Library/Application\ Support/heartbii
```

## Development

```sh
cargo test                # safe: does not touch the lid flag
cargo test -- --ignored   # sets and clears the real lid flag: lid open, heartbii quit
cargo fmt
cargo clippy --all-targets
scripts/bundle.sh         # builds target/heartbii.app
```

Project layout:

```
src/main.rs        # command line and the one-instance lock
src/app.rs         # menu bar item, menu, the 10-second loop
src/config.rs      # settings file
src/default.toml   # built-in settings
src/probe.rs       # agent activity, battery and heat readings
src/policy.rs      # the awake or sleep decision
src/hold.rs        # the caffeinate and lid guard child processes
src/lid.rs         # the kernel lid flag
src/icon.rs        # the menu bar icon, drawn in code
src/types.rs       # shared types
tests/guard.rs     # lid guard process test
scripts/bundle.sh  # builds and signs the app
```
