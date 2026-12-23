# Where typing spends CPU on Linux

On an Intel Iris Xe, almost all of the extra CPU time for large plans was
spent before GPUI submitted the scene. The app now reuses measured editor
rows and Slack preview groups while keeping the full keyboard and accessibility
tree. No GPU driver settings or GPUI dependencies changed.

## Typing after the changes

Each cell shows the mean of two successful release runs before and after the change on the same Intel Xwayland display. Test order was reversed for the second pair. CPU is measured as a share of one logical core.

| Seeded tasks | Process CPU | Main thread CPU | PSS (MiB) | RSS (MiB) |
|---:|---:|---:|---:|---:|
| 20 | 11.1% → 8.2% | 10.9% → 8.0% | 90.7 → 90.7 | 169.7 → 169.8 |
| 100 | 24.4% → 10.0% | 24.2% → 9.7% | 118.7 → 119.1 | 197.7 → 198.0 |

Process CPU fell by about 26% with 20 seeded tasks and 59% with 100. Memory use was similar. These are local typing measurements with a small sample size.

A separate diagnostic build counted calls to `ItemEditor::render` and
`slack::rich` between successive `PlanView::render` calls. With 100 existing
tasks and one new task, the most common frame went from 101 editor renders
to one, and from 303 rich-text lines built to 15. These counts describe work
inside the app. The GPU still receives a complete scene. Neither the counters
nor the experiments that skipped drawing are in the shipping code.

## Original renderer investigation

The test used the release profile at `3528f6c`, GPUI 0.3.0 and a 1600×1000
X display. Each run typed 92 characters at eight per second into a new task after
seeding the indicated number of tasks. The harness checked the saved title and
that typing resumed in the same field. CPU is the app process’s percentage of
one logical core. PSS is its proportional share of resident memory, excluding
separate compositor processes and any GPU memory outside process accounting.

| Display and renderer | Tasks | Normal CPU | CPU with draw skipped | Normal PSS |
|---|---:|---:|---:|---:|
| Xwayland, Intel Iris Xe | 20 | 8.3% / 8.8% | 7.8% / 8.8% | 94.1 MiB / 91.0 MiB |
| Xwayland, Intel Iris Xe | 100 | 26.6% / 21.4% | 26.6% / 22.7% | 121.1 MiB / 119.2 MiB |
| Xvfb, llvmpipe | 20 | 69.8% | 7.4% | 179.5 MiB |

The two Intel samples used opposite test orders. All Intel runs recorded 92
calls to GPUI’s top-level draw method. The first scene contained 239 quads and about 1,410 text sprites
at both plan sizes. The variation between runs exceeds the apparent savings
from skipping drawing on large plans. The single software pair recorded 110
calls normally and 92 with drawing skipped. It used a different display server,
so the hardware and software numbers describe two environments, not an isolated
GPU speedup. With 100 tasks on Intel, the main thread alone used 26.4% and
21.2% of one core, within 0.2 percentage points of the full process in each run.

## Memory at launch

In a separate native Wayland test, each run opened an empty temporary planner
directory. These are single samples four seconds after launch. They describe
startup memory and should be compared only within this table.

| Driver selection | Process PSS | Threads |
|---|---:|---:|
| Default | 87.3 MiB | 25 |
| Intel Vulkan only | 82.9 MiB | 25 |
| Mesa software rendering | 151.1 MiB | 54 |
| Mesa software rendering with `LP_NUM_THREADS=2` | 144.2 MiB | 29 |

The default run appeared to use Intel already. Limiting software rendering to
two threads saved about 7 MiB in this sample. Its effect on responsiveness
was not tested. Leave driver selection and thread limits at their defaults.

## Reproduce the typing workload

To rerun the normal workload on Linux, follow the [benchmark setup](../README.md#measure-cpu-and-memory-on-linux)
and check the renderer printed by the app.

```sh
python3 tools/ui/idle.py target/release/plannerslayer --xwayland --typing --items 20 --settle 2
python3 tools/ui/idle.py target/release/plannerslayer --xwayland --typing --items 100 --settle 2
```

The diagnostic build counted scenes at the start of
`gpui_renderer_wgpu::WgpuRenderer::draw`. In the skip runs it returned success
there during the timed interval only. Input, layout, scene construction and
persistence continued, but the window stopped updating. This isolates the effect
of skipping submission and presentation, including any changes in frame pacing.
The temporary GPUI patch was removed. A separate run that limited drawing to
640×180 pixels used 8.3% CPU on Intel with 20 tasks, the same as the first
full-frame run. Both diagnostic modes produced incomplete visual output.

## What changed

* [The document](../crates/app/src/document.rs) builds one row ID index on
  demand per revision. Editor rows, pending links and focus jumps share it.
  A grade’s unresolved notes are indexed once. Rows and the summary share a
  lazily computed grade signature until the plan changes.
* [The editor](../crates/app/src/plan_main.rs) uses the measured height of a
  collapsed task with GPUI’s view cache. Changes to the item, ordering, row
  count, language, available width or scale force normal measurement. Expanded
  rows and rows with AI issues still render directly. This keeps existing
  focus handles, field drafts, hit targets and the single narrow-window scroll
  area intact. No row needs an individual document subscription.
* [The preview](../crates/app/src/slack.rs) compares groups of eight ordered
  rows and rebuilds the groups whose contents or layout changed. Small plans
  use the direct path. The current message still supplies the clipboard,
  accessibility text and optional plain-text view. Formatting the message and
  comparing rows still take time proportional to plan length.
* The [large-plan scenario](../tools/ui/scenarios/27-large-plan.txt) exercises
  adding and moving a task, keyboard navigation, clipboard output, resizing,
  jumping to a validation issue, saving and switching language. The
  [graded scenario](../tools/ui/scenarios/14-ai.txt) checks that both the row
  and the summary mark the grade stale after an edit.

## Remaining tradeoffs

Caching keeps rows available for keyboard navigation and accessibility, so
memory still grows with plan size. The typing fixture uses complete tasks.
Plans with many open forms, scrolling, resizing and software rendering have
different costs. Measure those workloads separately before replacing the
scroll area with a variable-height virtual list.

GPUI clears the frame and replays the scene, including cached primitives.
Clipping alone would leave the rest of the window blank. Partial repainting
would need retained pixels, old and new bounds, and invalidation on resize,
scale changes and device loss.
