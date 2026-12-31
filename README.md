# heartbii

[![CI](https://github.com/trickylab/heartbii/actions/workflows/ci.yml/badge.svg)](https://github.com/trickylab/heartbii/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/trickylab/heartbii)](https://github.com/trickylab/heartbii/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

> Keeps your Mac awake while AI coding agents work, even with the lid closed, and lets it sleep when they stop.

<p align="center">
  <img src="docs/demo.gif" alt="The heartbii panel. opencode and Claude Code work and the Mac stays awake. Then both go idle and the Mac may sleep." width="420">
</p>
<p align="center"><em>The panel, with sample data.</em></p>

```sh
brew install trickylab/tap/heartbii
brew services start heartbii
```

Then click the pulse line in the menu bar. To close the lid while an agent works, switch on **Stay awake with lid closed** first.

heartbii needs no admin password, runs nothing as root, and adds no hooks to your agents. It knows 21 agents, among them opencode, Claude Code, Codex, Gemini CLI and Cursor CLI, and you can add your own.

This is an early version. [Status](#status) lists what has been tested, and [How it compares](#how-it-compares) says when another app is the better choice.

## Contents

- [Why heartbii?](#why-heartbii)
- [How it compares](#how-it-compares)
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
- [License](#license)

## Why heartbii?

- **It follows your agents.** A plain keep-awake tool holds the Mac awake until you switch it off. heartbii holds it only while an agent that is switched on shows work, and for 5 minutes after.
- **Lid closed too.** One switch keeps the Mac awake with the lid closed, with no admin password and no helper that runs as root.
- **Nothing to set up in your agents.** It looks at the files an agent writes and at its CPU use. You add an agent by its folder or its command name.
- **It gives up before the battery does.** On battery at 20% or less, or when the Mac runs hot, it lets the Mac sleep.
- **It says why.** The panel names the reason, for example `opencode working, 12s ago`, and shows the state of each agent.
- **It stays out of your files.** It reads file times, never file contents, and it makes no network connections.
- **It is small.** One 1.4 MB binary, native AppKit, no Dock icon. It uses about 15 MB of memory after start, and about 30 MB once you have opened a window. It checks every 10 seconds.

## How it compares

Other apps keep a Mac awake for coding agents too. These come closest, as of December 2026:

| | heartbii | [Snoozy](https://github.com/ruban-24/snoozy) | [Vigil](https://appsbymo.app/vigil) | [ClamDown](https://github.com/delef/ClamDown) |
| --- | --- | --- | --- | --- |
| Price | free, MIT | free, Apache 2.0 | $9.99, 7-day trial | free, Apache 2.0 |
| Lets the Mac sleep when the agents stop | yes | yes | yes | no, it has a switch and a timer |
| How it sees that an agent works | file times and CPU use | hooks in each agent | transcripts and CPU use, hooks for Claude Code | it does not look at agents |
| Agents | 21, and any you add | 9, and any command you start with `snoozy hold` | 13, and any app | any |
| Works with the lid closed | yes | yes | yes | yes |
| Helper that runs as root | no | yes | yes | yes |
| Sees that an agent waits for you | no | for most agents | for Claude Code | no |
| Notifications | no | Mac and phone | iPhone | when it switches itself off |
| Notarized by Apple | no | yes | yes | yes |

heartbii only sees that files change or that a process uses CPU. It cannot tell an agent that waits for your answer from one that is done, and in both cases the Mac may sleep after 5 minutes. If you want to hear that an agent needs you, use Snoozy or Vigil. ClamDown also drives the fans, which helps when a closed Mac runs hot. heartbii fits when you want no root helper and no hooks, or when your agent is not on the other lists.

`caffeinate -i` stops idle sleep, but closing the lid still puts the Mac to sleep. [Amphetamine](https://apps.apple.com/us/app/amphetamine/id937984704) can handle the lid, and holds the Mac awake by a switch, a timer or a trigger such as CPU use. Neither looks at what an agent is doing.

## Status

heartbii is an early version, built for and tested on one Mac: a MacBook Pro (M2) with macOS 27.3.

Checked on that Mac:

- The Mac stays awake while opencode works. The hold shows up in `pmset -g assertions`.
- With **Stay awake with lid closed** on, the Mac stays awake with the lid closed on battery. This was tested for 7 seconds. With the option off, the Mac sleeps at once.
- On low battery, heartbii drops the hold. This was seen at 11%, with `Sleep allowed: battery at 11%` as the reason.
- After `kill -9`, both helper processes exit within 3 seconds.
- Installed with Homebrew and started with `brew services`, heartbii comes back after a restart of the Mac.

Not checked yet:

- The Mac going to sleep by itself after the agents go idle.
- The lid closed for longer than 7 seconds, and connecting or disconnecting the charger or a display while the lid is closed.
- Detection of every agent except opencode. Their folders and process names come from documentation and package files, not from a test.
- The heat limit under real heat.
- The app on an Intel Mac. The tests pass on one, but the app itself has not been opened there.

## Requirements

- macOS. Only 27.3 on Apple silicon has been tried.
- To build from source: Rust 1.92 or newer and the Xcode Command Line Tools.

## Install

### Homebrew

```sh
brew install trickylab/tap/heartbii
brew services start heartbii
```

The second command starts heartbii now and at every login. To start it only when you want it, run `heartbii` in a terminal instead, and keep that terminal open.

To update:

```sh
brew upgrade heartbii
brew services restart heartbii
```

The app is signed ad hoc and is not notarized by Apple.

### From source

```sh
git clone https://github.com/trickylab/heartbii
cd heartbii
scripts/bundle.sh                         # builds target/heartbii.app
cp -R target/heartbii.app /Applications/
open /Applications/heartbii.app
```

To update, quit heartbii, delete `/Applications/heartbii.app`, and run the last three commands again. To start it at login, open System Settings, search for "Login Items", and add the app.

The commands in this README use a short name, which Homebrew installs. For a build from source, add this line to `~/.zshrc`:

```sh
alias heartbii=/Applications/heartbii.app/Contents/MacOS/heartbii
```

Use one of the two ways, not both. Only one heartbii runs at a time.

## Usage

### The panel

Click the menu bar icon to open the panel:

- **The top card** says whether heartbii holds the Mac awake, and why. Red means holding, gray means the Mac may sleep, orange means a problem.
- **Mode**
  - **Off**: heartbii does nothing.
  - **Always**: the Mac does not sleep from inactivity.
  - **Agents**: the Mac stays awake while an agent that is switched on works, and for 5 minutes after it stops.
- **Agents**: the agents found on this Mac, each with its state and a switch. heartbii ignores an agent that is switched off. The panel lists up to 8; **Edit…** shows them all.
- **Stay awake with lid closed**: applies only while heartbii is holding the Mac awake. See [Lid closed](#lid-closed).
- **Keep display on**: also stops the display from sleeping. Without it, the display can turn off and lock while the Mac stays awake and the agent keeps working.
- **Idle after**: minutes without work before an agent counts as idle.
- **Release at battery**: on battery at or below this percent, the Mac may sleep.

Every change is saved at once. Right-click the icon for a short menu with the status, the mode and **Quit**.

### The Agents window

**Edit…** in the panel opens a window with every agent heartbii knows.

- **Search** by agent name or process name. Cmd+F goes back to the search field.
- **Filter** by all agents, the ones on this Mac, or the ones that are switched on.
- **Edit** the watched files and folders, and the process name. **Reset to Built-in** brings back the original values of a built-in agent.
- **Add** an agent of your own. When a search finds nothing, one click adds an agent with that name. An agent you added can be deleted; a built-in one can only be switched off.

An agent is listed under **On this Mac** when one of its watched paths exists, or when its command is in a common install folder.

### The icon

<p align="center">
  <img src="docs/icon.png" alt="The heartbii menu bar icon in its two states, on a light and on a dark menu bar" width="380">
</p>
<p align="center"><em>Left: holding the Mac awake. Right: the Mac may sleep.</em></p>

A tall heartbeat spike means heartbii is holding the Mac awake. A small resting beat means the Mac may sleep.

heartbii checks every 10 seconds, every 2 seconds while a window is open, and after each change. After you start an agent, wait for the tall spike before you close the lid.

The name is a play on *heartbeat*: the icon is a pulse line, and a heartbeat is also the signal a process sends to say that it is still alive.

### The status line

The right-click menu and `heartbii status` show one of these lines. The panel shows the same reason in its top card.

| Line | Meaning |
| --- | --- |
| `Awake: opencode working, 12s ago` | That agent showed work 12 seconds ago. |
| `Awake: always on` | The mode is **Always**. |
| `Sleep allowed: agents idle` | No agent that is switched on showed work in the last 5 minutes. |
| `Sleep allowed: battery at 18%` | The Mac is on battery at 20% or less. |
| `Sleep allowed: Mac is hot` | macOS reports heavy thermal pressure. |
| `Off` | The mode is **Off**. |
| `Problem: ...` | heartbii could not hold the Mac awake, or could not set or clear the lid flag. The icon shows the resting beat. Do not close the lid. |
| `... (battery level unknown)`<br>`... (heat level unknown)` | That reading failed. heartbii keeps holding the Mac awake, but that safety limit is off until the reading works again. |

An orange line in the panel means that the settings file could not be read or saved. Point at it to read all of it, or run `heartbii status`.

## Agents

| Agent | Watched files or folders | Process name | At first start |
| --- | --- | --- | --- |
| opencode | `~/.local/share/opencode/opencode.db`, `~/.local/share/opencode/opencode.db-wal` | `opencode` | on |
| Claude Code | `~/.claude/projects` | `claude` | on |
| Codex | `~/.codex/sessions` | `codex` | on |
| pi | `~/.pi/agent/sessions` | `pi` | on |
| agy | `~/.gemini/antigravity-cli/conversations` | `agy` | on |
| Gemini CLI | `~/.gemini/tmp` | `gemini` | on |
| Copilot CLI | `~/.copilot/session-state` | `copilot` | on |
| Cursor CLI | `~/.cursor/projects` | `cursor-agent` | on |
| Factory Droid | `~/.factory/sessions` | `droid` | on |
| Goose | `~/.local/share/goose/sessions` | `goose` | on |
| Qwen Code | `~/.qwen/projects` | `qwen` | on |
| Kilo | `~/.local/share/kilo/kilo.db`, `~/.local/share/kilo/kilo.db-wal` | `kilo` | on |
| Kiro CLI | `~/.kiro/sessions/cli`, `~/Library/Application Support/kiro-cli` | `kiro-cli` | on |
| Cline | `~/.cline/data/sessions` | `cline` | on |
| Mistral Vibe | `~/.vibe/logs/session` | `vibe` | on |
| Grok Build | `~/.grok/sessions`, `~/.grok/agent-host/sessions` | `grok` | on |
| Amp | none, CPU only | `amp` | on |
| Aider | none, CPU only | `aider` | on |
| Crush | none, CPU only | `crush` | on |
| Hermes | `~/.hermes/state.db`, `~/.hermes/state.db-wal`, `~/.hermes/sessions` | `hermes` | off |
| OpenClaw | `~/.openclaw/agents` | `openclaw` | off |

Only the opencode row has been seen to work. The others come from the documentation and package files of each tool. Hermes and OpenClaw start switched off, because they can run in the background all day and would then keep the Mac awake.

An agent counts as working when one of these is true:

- **Files.** Something under its watched files or folders changed in the last 5 minutes. Folders are read 4 levels deep, and names that start with a dot are skipped.
- **CPU.** Its process and all the processes it started used 5% CPU or more, summed, at some check in the last 5 minutes. A process belongs to an agent when its program name, or the name of the script it runs, equals the process name.

To add an agent, use [the Agents window](#the-agents-window).

## Configuration

The panel and the Agents window write your settings to `~/.config/heartbii/config.toml`. You do not need to edit that file, but you can.

It holds only what differs from the built-in settings in [`src/default.toml`](src/default.toml), so new built-in agents appear after an update. Every key is optional:

| Key | Default | Meaning |
| --- | --- | --- |
| `mode` | `"agents"` | `"off"`, `"always"` or `"agents"`. |
| `lid` | `false` | **Stay awake with lid closed**. |
| `display` | `false` | **Keep display on**. |
| `idle_minutes` | `5` | Minutes without work before an agent counts as idle. |
| `battery_floor` | `20` | On battery, let the Mac sleep at or below this percent. |

An `[[agent]]` table with the name of a built-in agent changes that agent. Any other name adds one:

```toml
[[agent]]
name = "pi"
enabled = false                    # everything else stays built-in

[[agent]]
name = "My agent"
watch = ["~/.my-agent/sessions"]   # files or folders that change while it works
process = "my-agent"               # its command name, for the CPU rule; "" for none
```

Rules:

- An unknown key, a wrong value, or the same agent twice is an error. heartbii then uses the built-in settings and says so in the panel. It does not overwrite a file that it cannot read, so changes in the panel last until you quit.
- Quit heartbii before you edit the file, and start it again after. Saving from the app drops your comments.
- To read a file from another place, set `HEARTBII_CONFIG` to its path. This is for the command line: an app started from Finder or with `open` does not get the variables of your shell.

## Commands

```sh
heartbii status    # what each agent looks like right now, and the decision
heartbii lid off   # clear the lid flag by hand
heartbii --version
```

`heartbii status` prints one line per agent, then the battery and heat readings, then the decision. A shortened example:

```
opencode       on  idle=Some(3) why=file file 3s, cpu 12.4%, 9 procs
Hermes         off idle=None why= cpu 0.0%, 0 procs
battery=Discharging(55) thermal=Some(0)
Awake: opencode working, 3s ago
```

`idle` is the number of seconds since the agent last showed work, and `None` means no sign of it at all. `why` names the rule that gave that number: `file` or `cpu`. The command looks at every agent, also the ones that are switched off.

Only one heartbii app runs at a time. A second start exits at once with `heartbii: already running`.

## Lid closed

Closing the lid forces sleep, and an ordinary keep-awake hold cannot stop it. While heartbii is holding the Mac awake and **Stay awake with lid closed** is on, it sets a flag in the macOS kernel that turns lid sleep off. This needs no password.

The flag has no owner: it stays set after the process that set it is gone. heartbii therefore clears it in three places:

- when you switch the option off, when the hold ends, and when you quit;
- from a helper process, `heartbii lid hold`, which sets the flag again every second and clears it when heartbii is killed or crashes;
- at the next start of heartbii.

When the hold ends while the lid is closed, heartbii clears the flag and macOS is expected to put the Mac to sleep at once.

Two exceptions:

- heartbii does not clear the flag while an external display is connected. macOS sets the same flag for a docked Mac, and clearing it would put that Mac to sleep.
- `heartbii lid off` changes nothing while the app runs. Switch the option off in the panel.

If the Mac still stays awake with the lid closed after heartbii is gone, run `heartbii lid off` or restart the Mac.

> [!WARNING]
> With **Always** and **Stay awake with lid closed**, a Mac in a closed bag can stay awake and get warm until the battery is down to 20%, or to the percent you set.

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
4. The mode is **Always**: hold.
5. The mode is **Agents**: hold while at least one agent that is switched on showed work in the last `idle_minutes`.

The hold is a `/usr/bin/caffeinate` child process that is tied to heartbii, so it ends when heartbii ends, also after a crash.

## Privacy and safety

- heartbii reads the modification times of the watched files and folders. It reads no file contents, except its own settings file.
- In **Agents** mode, and while a window is open, it lists the running processes with `ps` at each check. It keeps the process ids, the CPU share, the program name and the script name, and drops the rest of each command line. It stores and logs none of this.
- It makes no network connections.
- It runs as you, never as root. It writes two files: your settings, `~/.config/heartbii/config.toml`, and an empty lock file, `~/Library/Application Support/heartbii/heartbii.lock`.
- The lid flag is an undocumented macOS interface. A macOS update can change or remove it.

## Known limits

- An agent that waits on a quiet command, for example `sleep` or a remote CI run, looks idle after 5 minutes.
- The CPU rule counts everything the agent started. A dev server or a busy tool that the agent left running keeps the Mac awake.
- Any change inside a watched folder counts as work, whatever made it.
- A process whose first argument has the name of an agent, for example `vim pi`, is counted as that agent.
- An agent that uses 5% CPU or more at an idle prompt never looks idle. This has not been measured.

## Troubleshooting

**The screen went dark and locked while an agent worked.** The display slept, the Mac did not. Switch **Keep display on** on if you want the screen lit.

**I picked a mode, but the icon stays on the resting beat.** Read the reason in the panel. On battery at 20% or less, heartbii lets the Mac sleep in every mode.

**The Mac slept when I closed the lid.** **Stay awake with lid closed** was off, or the icon showed the resting beat.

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

With Homebrew:

```sh
brew services stop heartbii
brew uninstall heartbii
```

For a build from source, quit heartbii, remove it from Login Items if you added it, and delete `/Applications/heartbii.app`.

Both ways leave your settings. To delete them too:

```sh
rm -rf ~/.config/heartbii ~/Library/Application\ Support/heartbii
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
src/app.rs         # menu bar item, right-click menu, the event loop
src/ui/mod.rs      # shared AppKit controls and messages
src/ui/panel.rs    # the panel under the icon
src/ui/agents.rs   # the Agents window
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
scripts/formula.sh # packs the Homebrew bottles and writes the formula
docs/gui.md        # why the windows look and work as they do
```

In a debug build, `HEARTBII_OPEN=1` opens the panel at start, `HEARTBII_OPEN=agents` opens the Agents window, and `HEARTBII_SHOT=file.png` draws the open one to a file.

To release, set the version in `Cargo.toml`, run `cargo build` so that `Cargo.lock` follows, commit to `main`, and push a tag with the same version, for example `v0.1.1`. GitHub Actions then tests, builds for Apple silicon and Intel, publishes the release, and updates the formula in [trickylab/homebrew-tap](https://github.com/trickylab/homebrew-tap).

## License

[MIT](LICENSE)
