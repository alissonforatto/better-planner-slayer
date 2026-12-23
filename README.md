# PLANNERSLAYER

Write your daily plan, track tasks and prepare updates and end-of-day reviews for Slack.
PLANNERSLAYER runs locally on Linux and macOS in **Brazilian Portuguese or English**.
It saves as you type and copies formatted messages for you to paste into Slack.

## Download and install

[Get the latest release](https://github.com/alissonforatto/better-planner-slayer/releases/latest).
Choose the file for your computer under **Assets**. You don't need Rust or Node.js to run the app.

| Computer | File ending |
| --- | --- |
| Ubuntu or Debian, 64-bit Intel or AMD | `-linux-amd64.deb` |
| Mac with Apple silicon (M-series) | `-macos-arm64.dmg` |
| Mac with an Intel processor | `-macos-x86_64.dmg` |

**Linux.** Open a terminal in the download folder and install the package with APT.
For [v0.2.0](https://github.com/alissonforatto/better-planner-slayer/releases/tag/v0.2.0), run

```sh
sudo apt install ./plannerslayer-0.2.0-linux-amd64.deb
```

The Linux package is built on Ubuntu 24.04 and requires glibc 2.39 or later.
Version 0.1.0 also launched successfully on Ubuntu 26.04.1 LTS. Ubuntu 22.04's
default glibc is too old. On Debian, APT checks whether your system meets the dependencies.

If you installed from source with `packaging/install.sh`, run `packaging/install.sh --uninstall`
from that checkout before installing the DEB. This removes the old per-user launcher and
autostart entry and keeps your plans.

**macOS.** Open the DMG and drag **PLANNERSLAYER** to **Applications**.
The app is signed ad hoc and has no Apple notarization. Gatekeeper or company policy may block it.

To verify a download, compare the output of `sha256sum <file>` on Linux or
`shasum -a 256 <file>` on macOS with the matching entry in the release's `SHA256SUMS.txt`.

## First plan

1. Choose **Português (Brasil)** or **English** during setup. Brazilian Portuguese is the default.
   You can switch instantly in **Settings** (**Configurações**). The app remembers your choice
   and preserves text you've already written.
2. Open **Planning** and add your work items, expected outcomes, time estimates and meetings.
3. Select **Copy** or press **Ctrl+Enter** on Linux or **Cmd+Enter** on macOS.
   Paste the plan as a top-level message in your Slack channel.
4. Use **Updates** to share progress and prepare your end-of-day review.

Keep the app open for weekday reminders at 09:30, 09:50 and 10:00 Brasília time.
Copying today's plan stops the reminders for that day, even if you haven't pasted it yet.
To start the app at login, add it to your desktop's startup applications or Mac login items.

## Recurring tasks and meetings

In **Planning** or **Settings → Routine**, open **Recurring tasks** or **Recurring meetings**.
Select **Add recurrence**, enter a name and duration in minutes, then choose a schedule.

- **Weekly** repeats on the selected weekdays. The default Daily meeting lasts 30 minutes on weekdays.
- **Monthly** repeats on the first, second, third, fourth, fifth or last occurrence of a weekday.
  Choosing the fifth Friday skips months with only four Fridays. Choosing the last Friday works every month.

Check the next three dates in the preview. **Save routine** applies the schedule to new plans.
**Save and add** also adds missing items to the displayed plan, keeping one-off edits.
To skip one occurrence, remove it from that day's plan. Schedules are local and do not sync with a calendar.

## Check and improve a plan

In **Planning → Issues**, select **Check plan · bot criteria**. The local estimate updates as you edit.
Select a suggestion to jump to its field. The check considers deliverables, expected outcomes,
validation, time estimates and dependencies. It cannot confirm Slack submission, posting time or the bot's actual rating.

With an assistant configured, **Improve plan with AI** sends the plan and review context to your selected provider.
Preview the suggestions, then choose **Apply changes** or **Discard**. **Undo changes** reverses the edits
until you edit the plan again. Task order, links, estimates, meetings, checklists and review status stay intact.

## Settings

Open **Settings** with the gear or press **Ctrl+,** (**Cmd+,** on macOS). Use **Profile** to change
your language, name or review folder. Save profile and AI edits with **Save settings**. Recurring tasks
and meetings have separate save buttons in **Routine**. Choose a theme and sidebar position in
**Appearance**. Language and appearance changes take effect immediately. Choose a tab to leave
Settings; unsaved edits wait there until you save them. **Cancel** or **Esc** discards them.

## Shortcuts

Use **Cmd** instead of **Ctrl** and **Option** instead of **Alt** on macOS.

| Keys | Action |
| --- | --- |
| Ctrl+1 to Ctrl+4 | Planning, Tasks, Updates, History |
| Ctrl+Enter | Copy the current tab's message for Slack |
| Ctrl+N | New work item |
| Alt+Up, Alt+Down | Move the item being edited |
| Ctrl+PageUp, Ctrl+PageDown | Previous day, next day |
| Ctrl+T | Today |
| Ctrl+S | Save now (the app also saves as you type) |
| Ctrl+, | Settings |
| Ctrl+Q | Quit |

## Data and integrations

Plans are `YYYY-MM-DD.json` files with Markdown copies in `~/.local/share/daily-plan`.
Set `PLANS_DIR` to use another folder. The [web app](https://github.com/alissonforatto/planner-slayer)
shares plan files and settings with the desktop app. If another program changes an open plan,
PLANNERSLAYER reloads it or asks which version to keep when you have unsaved edits.

| File in the plans folder | Contents |
| --- | --- |
| `.plannerslayer.json` | Settings shared with the web app |
| `.plannerslayer-native.json` | Theme, sidebar position and the last date copied |
| `.plannerslayer-language` | Desktop language preference |
| `.plannerslayer-meetings.json` and `.plannerslayer-tasks.json` | Recurring schedules |

The review repository is optional. **History → Refresh** runs `git pull --ff-only` in the local checkout.

AI drafts, grades and edits are optional. Depending on the action, your plan, notes and review context
go to Codex, Claude Code or GitHub Copilot through their command-line tools, or to the Anthropic API
using `ANTHROPIC_API_KEY`. Set `PLANNER_MODEL` to change the API model.

## Development

Install [stable Rust](https://rustup.rs). On macOS, install full Xcode and Python 3.
On Ubuntu or Debian, install the build dependencies with

```sh
sudo apt install build-essential clang pkg-config libfontconfig-dev libwayland-dev libxkbcommon-dev \
  libxkbcommon-x11-dev libxcb1-dev libvulkan1 dpkg-dev python3
```

Run `cargo run --locked -p plannerslayer` from the repository root. On Linux,
`packaging/install.sh --autostart` builds and installs a per-user copy that opens at login.

| Path | Contents |
| --- | --- |
| `crates/core` | Plan model, rubric checks, Slack messages, storage, review repository, AI. No UI code. |
| `crates/app` | The GPUI app. |
| `crates/rich-clipboard` | Copies HTML and plain text together, which GPUI and arboard cannot do on Linux. |
| `tools/golden` | Records what the web app and Chromium produce, for the core to match byte for byte. |
| `tools/ui` | Runs the real app in a private X display and checks scenarios. |

```sh
cargo test --locked --workspace
cargo build -p plannerslayer --features driver
for s in tools/ui/scenarios/*.txt; do node tools/ui/drive.mjs "$s"; done
```

The Linux UI scenarios need Node.js, `xvfb`, `xclip`, `xdotool`, `libfaketime`, `python3-pil`, `dbus-daemon` and `python3-dbus`. They never touch your plans,
desktop or AI accounts.

Geist is licensed under the SIL Open Font License (`crates/app/assets/fonts/OFL.txt`).

### Measure CPU and memory on Linux

Build with `cargo build --release --locked -p plannerslayer`. With Xvfb and xdotool installed, run

```sh
python3 tools/ui/idle.py target/release/plannerslayer --duration 45
python3 tools/ui/idle.py target/release/plannerslayer --typing --items 20
```

The default Xvfb display often uses software rendering. Add `--wayland` to run a Wayland client
inside Weston on Xvfb, or `--xwayland` to test an X11 client on a headless Weston GL compositor
that can access the GPU. Both modes need Weston with the kiosk shell and xdotool. The first needs
the Weston X11 backend and Xvfb. The second needs the headless backend, GL renderer and rootful Xwayland.

Check the app’s `Renderer` line for the selected device and software fallback. To check your regular
desktop session, launch `PLANNERSLAYER_LOG_GPU=1 target/release/plannerslayer` from a terminal.

The benchmark creates a temporary plan, types a task, waits for autosave and settles for five seconds.
The first command measures idle CPU. The second starts with 20 sample items, types eight characters
per second into a new task and checks the saved title. During typing it samples resident memory (RSS)
and the process’s proportional share of resident memory (PSS) every half second. Both commands report
process CPU as a percentage of one logical core, excluding the display server and compositor.
Each run checks that typing resumes in the same field after sampling. Compare optimized binaries on the same
machine and display backend, and repeat runs in reverse order to check for drift.
See the [renderer investigation](docs/renderer.md) for measured typing costs on Intel and software rendering.

## Build and share releases

The [release workflow](.github/workflows/release.yml) and local builds use the same scripts.
After installing the development dependencies, run the script for your platform from the repository root.
It reads the version from Cargo and writes the installer to `dist/`.

| Build host | Command |
| --- | --- |
| Ubuntu or Debian amd64 | `packaging/linux/build-deb.sh` |
| macOS, current architecture | `packaging/macos/build-dmg.sh` |

For wider Linux compatibility, build on the oldest distribution you support.
The DEB dependencies reflect the libraries on the build machine.
To build both Mac architectures on one Mac, run

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
packaging/macos/build-dmg.sh "" arm64
packaging/macos/build-dmg.sh "" x86_64
```

Share the files in `dist/` directly to avoid using Actions. From that folder, generate checksums
with `sha256sum *.deb > SHA256SUMS.txt` on Linux or `shasum -a 256 *.dmg > SHA256SUMS.txt` on macOS.

### GitHub Actions

For a test build, open [Actions → Release](https://github.com/alissonforatto/better-planner-slayer/actions/workflows/release.yml)
and choose **Run workflow**. Download the three artifacts from the run. Manual runs leave published releases unchanged.

To publish a new release, update the workspace version in `Cargo.toml`, run `cargo check --workspace`
to refresh `Cargo.lock`, and commit both files. Push the release commit to `main`, then tag that commit
with a new `vMAJOR.MINOR.PATCH` tag matching the Cargo version. For example, if the new version is 0.1.1, run

```sh
git tag -a v0.1.1 -m "PLANNERSLAYER v0.1.1"
git push origin v0.1.1
```

The workflow runs workspace tests on Linux, builds all three installers and publishes them
with `SHA256SUMS.txt` on [GitHub Releases](https://github.com/alissonforatto/better-planner-slayer/releases).
