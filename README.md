# PLANNERSLAYER

A native desktop app for writing the daily Slack plan and the end-of-day review. It is the Rust and
[GPUI](https://gpui.rs) successor of the [planner-slayer](https://github.com/alissonforatto/planner-slayer)
web app and reads and writes the same files, so both can be used side by side.

## What it adds to the web app

- **Deadline reminders.** A desktop notification at 09:30, 09:50 and 10:00 on weekdays, until you copy today's plan.
- **Safe with other programs.** If the web app changes a plan that is open here, the app reloads it. If you also
  have unsaved edits, it asks which version to keep. Plan files are replaced atomically, and a file that cannot be
  read is never overwritten.
- **Settings.** Click the gear or press Ctrl+, to open the settings page. Save **Perfil** and **IA** with
  **Salvar configurações**. Under **Rotina**, save recurring tasks and meetings separately. **Voltar** or Esc
  returns to the previous tab and discards unsaved edits.
- **Personal themes.** Select **Aparência** to choose System, Light, Dark, Dracula, Nord, Cyberpunk 2077, Matrix, Solarized Light, Candy Pop or Blueprint. Under **Painel lateral**, choose **Do tema**, **Esquerda** or **Direita**. The position applies across themes in two-column windows. Both preferences are saved locally.
- **Keyboard first.** See the shortcuts below.
- **No server.** There is no port, browser tab or Node.js to keep running.

It has no phone or LAN access. Keep the web app for that.

## Install

On Ubuntu or Debian, with the current stable [Rust](https://rustup.rs) (tested with 1.100):

```sh
sudo apt install build-essential pkg-config libfontconfig-dev libwayland-dev libxkbcommon-dev \
  libxkbcommon-x11-dev libxcb1-dev libvulkan1
packaging/install.sh --autostart
```

`--autostart` opens the app at login. Reminders only work while the app is open. Leave the flag out to start it
yourself, or run `packaging/install.sh --uninstall` to remove it. Your plans are never deleted.

## Recurring tasks and meetings

Under **Planejamento** or **Configurações**, open **Tarefas recorrentes** or **Reuniões recorrentes**. Choose **Adicionar recorrência**, enter a name and duration in minutes, and choose a rule.

- **Semanal** repeats on each selected weekday. The 30-minute Daily defaults to Monday through Friday. The inventory task is an optional example.
- **Mensal** repeats on the selected weekday's first, second, third, fourth, fifth or last occurrence. For example, **Mensal → 1ª → Sex** means the first Friday of each month. **5ª** skips months without a fifth occurrence. **Última** always matches once a month.

The three-date preview starts from the displayed plan date. Tasks can also include an expected outcome, validation and a link. Each new occurrence starts with a fresh review. Save with **Salvar rotina**. Existing saved dates keep their own changes. **Salvar e adicionar** fills in missing names for the displayed date, preserving one-off changes. To skip a single occurrence, remove it from that day's plan.

Schedules are local to the plans folder in `.plannerslayer-meetings.json` and `.plannerslayer-tasks.json`. There is no calendar connection.

## Checking and improving a plan

In **Planejamento → Pendências**, select **Verificar plano · critérios do bot**. The local estimate updates as you edit. Select a suggestion to focus the field it refers to. This heuristic uses the current plan's deliverables, expected outcomes, validation, timeboxes and dependencies. It cannot verify Slack submission, posting time or the team's actual rating.

With an assistant configured, **Melhorar plano com IA** sends the current plan and review context through your selected provider. Preview proposed text and the estimated result, then choose **Aplicar ajustes** or **Descartar**. **Desfazer ajustes** reverses the text changes before you edit the plan again. The improvement action preserves task order, links, estimates, meetings, checklists and review status.

## Shortcuts

| Keys | Action |
| --- | --- |
| Ctrl+1 to Ctrl+4 | Planejamento, Tarefas, Atualizações, Histórico |
| Ctrl+Enter | Copy the current tab's message for Slack |
| Ctrl+N | New work item |
| Alt+Up, Alt+Down | Move the item being edited |
| Ctrl+PageUp, Ctrl+PageDown | Previous day, next day |
| Ctrl+T | Today |
| Ctrl+S | Save now (the app also saves as you type) |
| Ctrl+, | Settings |

## Data

Plans are `YYYY-MM-DD.json` files with Markdown copies in `$PLANS_DIR`, by default `~/.local/share/daily-plan`.
Settings are in `.plannerslayer.json`, shared with the web app. `.plannerslayer-native.json` holds the theme and the
last day whose plan was copied.

The review repository is optional and read-only. **Atualizar** runs `git pull --ff-only` in it.

AI drafts and grades are optional too. They send your plan, notes and the review context to the assistant you pick:
Codex, Claude Code or GitHub Copilot through their own command-line tools, or the Anthropic API with
`ANTHROPIC_API_KEY`. `PLANNER_MODEL` changes the API model.

## Development

| Path | Contents |
| --- | --- |
| `crates/core` | Plan model, rubric checks, Slack messages, storage, review repository, AI. No UI code. |
| `crates/app` | The GPUI app. |
| `crates/rich-clipboard` | Copies HTML and plain text together, which GPUI and arboard cannot do on Linux. |
| `tools/golden` | Records what the web app and Chromium produce, for the core to match byte for byte. |
| `tools/ui` | Runs the real app in a private X display and checks scenarios. |

```sh
cargo test -p planner-core
cargo build -p plannerslayer --features driver
for s in tools/ui/scenarios/*.txt; do node tools/ui/drive.mjs "$s"; done
```

The UI scenarios need Node.js, `xvfb`, `xclip`, `xdotool`, `faketime` and `python3-dbus`. They never touch your plans,
desktop or AI accounts.

Geist is licensed under the SIL Open Font License (`crates/app/assets/fonts/OFL.txt`).
