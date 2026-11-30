# KawaiiDesk – AI Desktop Companion

A little creature that lives on your Windows desktop. **This is the Phase 2 build:** the desktop "stage" with one test companion (a procedurally drawn panda head) that you can click, drag between monitors and drop. Real animation arrives in Phase 3.

## What this build does

| Feature | How to see it |
|---|---|
| Transparent, always-on-top companion with no background | The panda sits on your taskbar, three quarters of the way across the main monitor |
| Per-pixel click-through | Click **between the panda's ears**: the click goes to the window behind it |
| Never steals focus | Type in Notepad, click the panda, keep typing: the text still goes to Notepad |
| Click reaction | A short squash ("boop") |
| Drag and drop | Drag it anywhere, including onto other monitors |
| DPI-aware size | It is drawn at each monitor's own scaling (bigger on 150 % than on 100 %) |
| Safe drop | If you drop it half off-screen or on the taskbar, it slides back fully into view |
| Reacts to display changes | Changing scaling, moving the taskbar or unplugging a monitor keeps it visible |
| Tray menu | Show companion · Bring companion back · Debug overlay · Copy diagnostics · Quit |

**Not in this build yet:** gravity and walking (Phase 3), standing on app windows (Phase 4), idle behaviour (Phase 5), settings UI and other characters (Phase 6), AI chat (Phase 7). For now the panda simply stays wherever you drop it.

## One-time setup (Windows 10 or 11)

1. **Microsoft C++ Build Tools.** Download from <https://visualstudio.microsoft.com/visual-cpp-build-tools/>, run the installer and tick **"Desktop development with C++"** (this includes MSVC and the Windows SDK).
2. **Rust.** Download `rustup-init.exe` from <https://rustup.rs> and accept the defaults (the MSVC toolchain).
3. Open a **new** terminal and check that both work:
   ```powershell
   rustc --version   # needs 1.85 or newer
   cargo --version
   ```

Node.js isn't needed until Phase 6 (the settings window).

## Run it

```powershell
cd C:\DDDDDDDDDDDDDDdd
cargo run
```

The first build downloads and compiles about 400 crates, so it takes a few minutes. Later builds take seconds. A debug build opens a console window that shows any errors.

For performance measurements, use the optimised build (no console window):

```powershell
cargo run --release
```

## Phase 2 test gate

Work through these in order and note any that fail. Afterwards, use **tray → Copy diagnostics** and paste the result along with your notes.

| # | Test | Expected |
|---|---|---|
| 1 | Start the app | Panda on the main monitor's taskbar; tray icon present; **no** taskbar button; **not** in Alt-Tab |
| 2 | Move the mouse over the panda, then between its ears | Hand cursor only over the panda's pixels; normal cursor in the gap and around it |
| 3 | Put Notepad behind the panda and click **between the ears** | Notepad receives the click |
| 4 | Click the panda | Short squash animation |
| 5 | Type in Notepad, click the panda, keep typing | Text keeps going into Notepad (focus not stolen) |
| 6 | Drag the panda around | Follows smoothly; the point you grabbed stays under the cursor |
| 7 | Drag it to every monitor | Size matches each monitor's scaling (e.g. 128 px at 100 %, 192 px at 150 %) |
| 8 | Drop it half off a screen edge, then on the taskbar | It slides back fully inside the visible area |
| 9 | Tray → **Debug overlay** | Green line on top of each taskbar (floor), blue at the top (ceiling), amber at the sides (walls), pink where monitors connect (open edge). The label shows the right resolution and scale. Turn it off again |
| 10 | With the overlay on, change scaling in Settings → Display, or toggle taskbar auto-hide | Overlay and panda update within about half a second |
| 11 | Tray → uncheck **Show companion**, re-check it, then **Bring companion back** | Hides, shows, then returns to the main taskbar |
| 12 | Switch virtual desktop (Win + Ctrl + →) | *Note what happens*: whether the panda follows you is one of the open questions for this phase |
| 13 | Leave the panda alone for 1 minute (mouse away from it). Copy diagnostics, wait 1 more minute, copy again | Second report: CPU about 0.00 % "over the last 00:01:00"; "0 wake-ups in the last 10 s"; working-set memory noted. Compare with Task Manager → Details → `kawaiidesk.exe` |
| 14 | Tray → **Quit KawaiiDesk** | Panda and tray icon disappear; the process exits |

Notes:
- The debug overlay covers each monitor with a transparent window. While it's on, Windows may treat that like a full-screen app (for example, by holding back notifications), so turn it off when you've finished testing.
- If something goes wrong, the tray icon's tooltip shows the last error, and in debug builds the console prints it too.

## Project layout

```
Cargo.toml                 workspace
crates/kawaii-core/        platform-independent logic, unit-tested anywhere
  src/geom.rs              points, rectangles, spans
  src/monitors.rs          monitor map → floors, ceilings, walls, open edges; rescue logic
  src/sprite.rs            premultiplied BGRA bitmaps (UpdateLayeredWindow's format)
  src/test_panda.rs        procedural test sprite (replaced by sprite packs in Phase 3)
  src/overlay.rs           debug overlay drawing
  src/stats.rs, diagnostics.rs
src-tauri/                 the Windows app
  src/main.rs              Tauri bootstrap, tray-only lifecycle
  src/tray.rs              tray menu → stage commands
  src/stage/               the native stage thread
    mod.rs                 thread, message loop, command channel
    runtime.rs             stage state: input, commands, display changes, frame pacing
    companion.rs           the companion window: click, drag, drop, DPI
    layered.rs             DIB + UpdateLayeredWindow
    window.rs              window classes and procedures
    monitors.rs            monitor enumeration
    overlay.rs, text.rs    debug overlay windows and labels
    timer.rs               high-resolution frame timer
  src/sys/                 clipboard, process stats, error dialog
```

How it fits together: the Tauri main thread owns only the tray. A dedicated **stage thread** owns the companion's layered window and sleeps until there is input, a tray command or a timer deadline. Windows hit-tests layered windows by their alpha channel, which is what makes the empty pixels click-through. The full design is in the project's `ARCHITECTURE.md`.

## Development

```powershell
cargo test -p kawaii-core          # unit tests (also run on Linux/macOS)
cargo clippy --all-targets         # lints
cargo fmt --all                    # formatting
```

The app icons are rendered from the test panda:

```powershell
cargo run -p kawaii-core --example export_test_panda -- 512 > panda.rgba   # raw RGBA, 512×512
```
