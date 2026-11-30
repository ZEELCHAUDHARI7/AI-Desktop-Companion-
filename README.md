# KawaiiDesk – AI Desktop Companion

A little creature that lives on your Windows desktop. **This is the Phase 3 build:** Bao the panda drops onto your screen and lives there. He walks, turns, sits, falls asleep, wakes up and stretches, and gets dizzy after a big fall. You can pick him up, carry him between monitors, throw him around and poke him.

## What this build does

| Feature | How to see it |
|---|---|
| Animated companion | Bao drops in from the top of the main screen, lands on the taskbar, then wanders on his own |
| Behaviours | Stands, walks, turns around, sits, falls asleep (with floating Zzz), wakes up and stretches |
| Physics | Gravity, falls, soft and hard landings (hard landings make him dizzy), and bounces off screen edges |
| Pick up and throw | Drag him and he dangles; let go slowly and he drops; flick and he tumbles through the air |
| Poke | Click him: he hops with a heart. Click while he's asleep: he wakes up |
| Per-pixel click-through | Clicks anywhere around him, including the gaps between his ears, arms and legs, reach the window behind |
| Never steals focus | Clicking or dragging him doesn't take keyboard focus from the app you're typing in |
| Multi-monitor | He walks across monitors that touch, falls to a lower monitor, and rescales to each monitor's scaling |
| Display changes | If the taskbar moves or auto-hides, or a monitor is unplugged, he falls to the new floor or drops back in |
| Tray menu | Show companion · Bring companion back · Debug overlay · Copy diagnostics · Quit |

**Not in this build yet:** standing on app windows, climbing and ropes (Phase 4), idle-time behaviour and personality (Phase 5), settings UI and other characters (Phase 6), AI chat (Phase 7).

## One-time setup (Windows 10 or 11)

1. **Microsoft C++ Build Tools**: `winget install --id Microsoft.VisualStudio.2022.BuildTools --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"`
2. **Rust**: `winget install --id Rustlang.Rustup`, then open a new terminal and run `rustup default stable`
3. If Windows **Smart App Control** is on, builds fail with *"An Application Control policy has blocked this file (os error 4551)"*. Turn it off in Windows Security → App & browser control → Smart App Control settings.

## Run it

```powershell
cd C:\DDDDDDDDDDDDDDdd
cargo run              # debug build, with a console that shows errors
cargo run --release    # optimised build, no console; use this for performance numbers
```

## Phase 3 test gate

Note anything that doesn't match, then use **tray → Copy diagnostics** and paste the report along with your notes.

| # | Test | Expected |
|---|---|---|
| 1 | Start the app | Bao falls from the top of the main screen, lands on the taskbar and gets dizzy (stars) for a moment |
| 2 | Watch for 2–3 minutes without touching him | He idles (blinking), walks both ways (turning first), sits down, sometimes falls asleep with Zzz, then wakes with a stretch and yawn |
| 3 | Watch him walk | Smooth movement with no jitter; legs and arms swing; he never walks off the end of the taskbar |
| 4 | Click him while he's awake | Happy hop with a heart |
| 5 | Click him while he's asleep | He wakes up and stretches |
| 6 | Hover over him, then between his ears and around his legs | Hand cursor only on his pixels |
| 7 | Type in Notepad, click Bao, keep typing | Text keeps going into Notepad |
| 8 | Drag him slowly and hold | He dangles with squeezed eyes and a sweat drop; the point you grabbed stays under the cursor |
| 9 | Let go after holding still | He falls straight down and lands |
| 10 | Fling him sideways, fast | He tumbles, bounces off the screen edge and may bounce on the floor; a big drop makes him dizzy |
| 11 | Fling him upwards | He hits the top of the screen and falls back |
| 12 | Drop him over the taskbar or half off-screen | He's pulled back inside and falls to the floor |
| 13 | Multi-monitor: drag him to every monitor and let go | He falls to that monitor's floor at the right size for its scaling |
| 14 | Multi-monitor: if two monitors touch, wait for him to walk across | He walks over if the floors line up, and drops down if the next one is lower |
| 15 | Toggle taskbar auto-hide (Settings → Personalization → Taskbar) | He falls to the new floor |
| 16 | Tray → **Debug overlay** | Green floors, blue ceilings, amber walls, pink open edges; turn it off again |
| 17 | Tray → uncheck **Show companion**, re-check it, then **Bring companion back** | Hides, shows, then drops in from the top again |
| 18 | Leave him **sleeping** for a minute with the mouse away from him, copy diagnostics, wait another minute, copy again (use `cargo run --release`) | CPU about 0.0x % "over the last 00:01:00"; about 4 wake-ups per second while asleep; working-set memory noted |
| 19 | Tray → **Quit KawaiiDesk** | Bao and the tray icon disappear; the process exits |

## Project layout

```
Cargo.toml                 workspace
packs/panda/               Bao's character pack (pack.json + one PNG sheet per animation)
docs/PACK_FORMAT.md        character pack format v1
crates/kawaii-core/        platform-independent logic, unit-tested anywhere
  src/creature.rs          physics (gravity, throws, bounces, walking) and the wander brain
  src/world.rs             floors, ceilings and walls built from the monitor layout
  src/anim.rs              clips and frame timing
  src/pack.rs              pack loading and validation
  src/sprite.rs            premultiplied BGRA bitmaps, PNG decode and encode, resampling
  src/vector.rs            anti-aliased vector rasterizer (used by the art baker)
  src/monitors.rs, geom.rs, overlay.rs, stats.rs, diagnostics.rs, rng.rs
tools/art-baker/           dev tool that draws Bao (rig.rs + poses in bao.rs) and writes packs/panda
src-tauri/                 the Windows app
  src/main.rs, tray.rs     Tauri bootstrap, tray menu
  src/packs.rs             built-in packs embedded in the .exe
  src/stage/               the native stage thread
    companion.rs           layered companion window: frames, mirroring, grab, drag, throw, poke
    runtime.rs             stage state: input, commands, display changes, timing
    mod.rs, window.rs, layered.rs, monitors.rs, overlay.rs, text.rs, timer.rs, events.rs
  src/sys/                 clipboard, process stats, error dialog
```

**How it fits together:**
- The Tauri main thread owns only the tray.
- A dedicated **stage thread** owns Bao's layered window and runs the creature simulation. It wakes only when something is due: a 60 Hz physics step while he moves, the next animation frame while he idles (about 4–6 per second), a behaviour change, or your input. A sleeping Bao costs almost nothing.
- Windows hit-tests layered windows by their alpha channel, which is what makes the empty pixels click-through.

The full design is in the project's `ARCHITECTURE.md`.

## Development

```powershell
cargo test -p kawaii-core          # unit tests + a 30-minute randomised behaviour simulation
cargo clippy --all-targets         # lints
cargo fmt --all                    # formatting
cargo run --release -p art-baker -- packs/panda --preview bao-preview.png   # re-draw Bao
```
