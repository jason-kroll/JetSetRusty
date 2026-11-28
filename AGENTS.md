# AGENTS.md

This file provides guidance to coding agents when working with code in this repository. It follows the cross-tool `AGENTS.md` convention (read by Vibe, Claude Code, Codex, Gemini CLI, and others) rather than a tool-specific filename; `CONVENTIONS.md` holds the short hard rules.

## What This Is

A Rust port of the 1984 ZX Spectrum game "Jet Set Willy" (originally by Matthew Smith), incrementally porting an existing C/SDL2 implementation. Gameplay is 100% identical to the original. The project adds per-pixel coloring (no color clash), polyphonic music, and stereo SFX.

## Build & Run

```bash
cargo build           # debug build
cargo build --release # optimized
cargo run             # run the game (fullscreen)
cargo run -- --windowed  # run in a resizable window instead
cargo test            # golden-frame regression tests (see *Regression tests*)
```

Dev flags (parsed in `game_main.rs::parse_flags`): `--windowed` opens a resizable window at an integer scale of the full 272x208 screen (game area + border, e.g. 1088x832 on 1080p — see `misc.rs::windowed_size`) instead of fullscreen; the main loop re-runs `video_viewport` every frame against the window's current drawable size, so the game stays letterboxed at 4:3 with the border colour filling the bars whatever shape a tiling WM gives it. `--items N` overrides the remaining-item count at game start. Both compose; under `--replay` they are ignored (replay never initialises SDL, so the golden hashes are unaffected).

**Required tools:** `build-essential cmake` — no system SDL package is needed.

SDL3 comes from the `sdl3` crate's `build-from-source-static` feature: `sdl3-sys` compiles SDL 3.x from source and links it statically, so a fresh clone builds on any Linux (including distros without `libsdl3-dev`, e.g. Ubuntu/Pop!_OS 24.04) and the binary has no runtime SDL dependency. The cost is a slower first build. Which SDL gets compiled is pinned by the committed `Cargo.lock` (`sdl3-src`, currently 3.4.20), not by the `"0.22"` requirement in `Cargo.toml`; CI runs every cargo step with `--locked` and logs that pin, so a lockfile change fails the run instead of silently building a different SDL. `build.rs` no longer probes pkg-config; it only sets `env!("BUILD")` to a datestamped version string used in the loader screen. **No C is compiled by this crate** — the game is 100% Rust (all sound comes from the `audio.rs` synth; SDL2_mixer was never used).

## Architecture

The C→Rust port is **complete: the game is 100% Rust** (no C is compiled), and as of the latest commits the shared mutable state has been consolidated into a single Rust-owned world: the owned `Game` value (OWNED-GAME-STATE, complete through Phase 8: `31c7977`, `e754746`, `d6ad51b`, `41d4504`, `3072402`, `fcc9a34`, `5b905dd`, `84a6bb1`, `de61fb4`, `1dc6b41`, `79a105f`, `eb6f789`). `GAME_STATE` is gone entirely. The transitional C-ABI globals (`cglobals.rs` plus the `miner.rs` globals) — and finally `cheatEnabled` (commit `0546a8e`) — have **all been dissolved**, and the two-world sync layer that mirrored them has been deleted (see *Migration status* below). Both the entry point (`main.rs`) and the main loop (`game_main.rs::run`) live in Rust; each owns a `Platform` impl (`SdlPlatform` in game_main.rs, `ReplayPlatform` in replay.rs — see `platform.rs`) and drives the loop: poll a per-frame `FrameInput`, run `Game::frame`, present. Game code never touches SDL or platform statics; it reads the input snapshot stored on `Game` (`game.input`) and drives the loop through the screen state machine in `dispatch.rs`:

```
Game::frame — one tick: run the queued Pending one-shot, then each of the frame's input events through the screen's responder, then the screen's ticker and drawer
Screen     — the current screen + phase (Loader/Codes/Title/Game/Die/GameOver), matched in dispatch.rs's run_pending/run_responder/run_ticker/run_drawer
Pending    — a one-shot transition queued for the start of the next frame
```

This is one `Copy` `Dispatch { screen, pending }` owned by the `Game` value (`game.dispatch`, since OWNED-GAME-STATE Phase 3, `e754746`), with `set_screen`/`queue_pending` methods on `Dispatch`, plus the flash flag, which lives on `Game` (`game.flash`). The current input key is not stored: `Game::frame` passes each polled key to `run_responder(game, key)` and on to the screen's responder (only responders read it). It is main-thread only, so no synchronization is needed. A transition works by assigning the state: `queue_pending(Pending::Enter(Screen::Title(..)))` fires at the next frame's step 1, while `set_screen(..)` is visible to later handler reads in the same frame. (This replaced the C-era `EVENT` fn-pointer slots — `Option<fn()>` globals mutated at runtime — in the `FN-POINTER-DISPATCH` plan.)

### Ported to Rust (`src/*.rs`)

| Module | Role |
|--------|------|
| `main.rs` | Entry point — calls `game_main::run()` |
| `platform.rs` | The platform seam: `FrameInput` (one frame's one-shot events + held-key slot table + `Joy` snapshot) and the `Platform` trait (`poll_frame`/`running`/`present`), plus the SDL key tables (`SDL_KEYS`/`SDL_SCANCODES`), `keycode_i32`, `map_keycode`, `key_for_sym`, and the pure `map_joy_event`. Game code imports only this module, never the platform impls. |
| `game_main.rs` | Live-play platform: `SdlPlatform` owns all SDL state (window/canvas/textures, event pump, joystick, audio stream) via the `sdl3` crate's safe API and implements `Platform`; `run()` is arg parsing + `SdlPlatform::new` + the wall-clock-paced main loop (see *Frame pacing*) calling `poll_frame` → `Game::frame` → `present`. The audio callback (`AudioCallback` impl → `audio_output`) runs on SDL's audio thread. |
| `dispatch.rs` | The screen state machine: `Dispatch { screen, pending }` owned by `Game` (`game.dispatch`), the `Screen` enum with per-screen phase enums, `Pending` one-shots, and the `run_pending`/`run_responder`/`run_ticker`/`run_drawer` matches. These four stay free fns taking `&mut Game` (METHODS.md Rule C — the only ones left), called from `Game::frame` |
| `replay.rs` | Headless deterministic replay (`jetsetrusty --replay <script>`) for the regression tests: `ReplayPlatform` turns the script into per-frame `FrameInput`s, fixed RNG seed, lockstep audio, per-frame FNV-1a hashes of video and audio. No SDL. |
| `common.rs` | `WIDTH=256`, `HEIGHT=192`, `Key` enum |
| `video.rs` | Full rendering engine — the `Video` type (pixel buffer + palette-index framebuffer + border, held by `Game` as `game.video`), sprite drawing, two character sets (8px/128-char and 16px/96-char) |
| `misc.rs` | 16-color `VIDEO_COLOUR` palette, `Timer` struct, `video_viewport` |
| `rng.rs` | Safe-Rust vendoring of glibc's TYPE_3 `rand`/`srand` (wall-clock seed in live play, fixed seed in replay), pinned to libc's exact sequence by unit tests plus the golden replays; the generator itself lives in the owned `Game` in `game.rs` (OWNED-GAME-STATE Phase 2, `31c7977`), seeded via `Game::new` |
| `cheat.rs` | "writetyper" cheat detection, level selection (rooms 0-59 via 30 keys, Shift adds 30). The cheat flag lives on `Game` (`game.cheat_enabled`; the old `static mut cheatEnabled` is gone). |
| `die.rs` | Death animation and life-loss sequence |
| `audio.rs` | Square-wave synth — a pure `Mixer` (8 channels: 3 SFX + 5 music, polyphonic sequencer, stereo panning) behind one `Mutex`, driven by `AudioCommand`s queued on `Game` and applied at dispatch step boundaries; back-channel (`MUSIC_PLAYING`/`MUSIC_CLOCK`) via atomics |
| `title.rs` | Title screen — JSW logo, scrolling ticker, starts music |
| `gameover.rs` | Game over animation — boot kicks Willy, then returns to title |
| `loader.rs` | Loading screen — flashing text, loading bar, copy protection flow |
| `levels.rs` | Level data and room layout definitions, plus the mutable level state (`LevelsFx`, held boxed by `Game` as `game.levels`) |
| `rope.rs` | Rope swing physics and rendering |
| `codes.rs` | Copy-protection code entry and validation |
| `game.rs` | Port of `game.c`/`game.h` — complete (no `unimplemented!()` stubs). Owns the `impl Game` orchestrators (`do_game_ticker`, `do_game_drawer`, `game_init_room`, `clock_ticker`, `game_change_level`, `game_game_reset`, `game_pause`, `frame`, …; METHODS.md M4/M6) and the owned `Game` world (rng, dispatch, miner, all scalar/clock/Willy-adjacent fields — see below). Calls robot physics via `game.robots.*` methods in `robots.rs`. |
| `miner.rs` | Port of `miner.c` — Willy physics (`miner_*`): input, jump/fall/walk, ramps/conveyors, collision, item pickup, sprite rendering. Willy's state lives in the owned `Game` (`game.miner` plus `game.miner_willy_rope` / `game.miner_attr_split`); no shared globals remain here. The `miner_*` orchestrators are `impl Game` methods in this file and `MinerFx` holds the save/seq helpers (METHODS M2); only the pure physics leaves (`solid_check`, `is_solid`, `jump_step`, `ground_check`, `fall_step`, `decide_movement`) stay free fns with `&Miner`/`&mut Miner` params. `Miner` is `Clone` but not `Copy` (`fcc9a34`), so a by-value read of `game.miner` is a compile error. |
| `robots.rs` | Port of `robots.c` — the guardians: per-room hostile sprites, the toilet, Maria, the two screen-crossing arrows. Robot state (`robotThis[8]`) lives in `game.robots: RobotsState` (fields private to robots.rs); each robot's movement/draw behaviour is a `Move`/`Draw` enum matched in `Robot::step`/`draw`; the former `robots_*` entry points are `RobotsState` methods (METHODS M1) taking the narrow reads they need — `ticker(&mut self, miner: &Miner, clock_ticks: i32)`, `drawer(&mut self, video: &mut Video)`, etc. |

### Migration status — Milestone 2 complete

`build.rs` compiles **no** C files, and **every** shared mutable global has now been dissolved into the owned `Game` (OWNED-GAME-STATE complete, `eb6f789` last; `GAME_STATE` was deleted in Phase 5, `5b905dd`):

- `cglobals.rs` — deleted (`0ef7c71` dropped the module, `2405a54` the file); the 13 ex-`game.c` globals (`gameLevel`, `gameLives`, `levelBorder`, `gameScoreClock`, `gameTimer`, …) all live as fields on `Game`.
- `common.rs` — the `c_*` `#[link_name]` alias block is gone; **no `#[link_name]` aliases remain anywhere in `src/`.**
- `miner.rs` — `minerWilly` / `minerWillyRope` / `minerAttrSplit` dissolved into `Game` (`game.miner` / `game.miner_willy_rope` / `game.miner_attr_split`).
- `cheat.rs` — `cheatEnabled` dissolved into `Game.cheat_enabled` (`0546a8e`, moved in Phase 4a `d6ad51b`).

The teardown that followed deleted the vestigial scaffolding: the orphaned `cglobals.rs`, the empty `c_*` placeholder block in `common.rs`, the `sync_c_to_rust`/`sync_rust_to_c` bridges and their 34 call sites, the `{ }` scopes that existed only to drop mutex guards before a sync call, and the stale two-world comments (`robots.rs` header, `game.rs`). Those guard-dropping scopes were later removed by the atomic-mirrors plan, and OWNED-GAME-STATE Phase 5 (`5b905dd`) then moved the miner itself into `Game`, deleting the last lock (see Borrow rule below).

The C-ABI shed is **complete**: there are no `#[unsafe(no_mangle)]` items, no `static mut`, and no `unsafe extern "C"` call decls left in `src/`. All former extern-decl entry points (`level_ticker`/`level_init`, `rope_ticker`/`rope_init`, `miner_*`, `robots_*`, `video_*`, …) are now methods on their owning types (`impl Video`, `impl LevelsFx`, `impl RopeState`, `impl RobotsState`, `impl Game`, …; METHODS.md, `bdff85a` last) — the only free fns taking `&mut Game` are dispatch.rs's `run_pending`/`run_responder`/`run_ticker`/`run_drawer` (Rule C), and the pure leaves stay free fns imported with `use`. No fn-pointer dispatch slots remain anywhere in `src/` (the C `EVENT` type became `dispatch.rs`'s `Screen` state machine; the rope/clock/audio sub-slots became a `bool`, a `bool`, and an `SfxHandler` enum). SDL is used entirely through the `sdl3` crate's safe API, and libc `rand`/`srand` is vendored in safe Rust in `src/rng.rs` (glibc's TYPE_3 generator, pinned to libc's exact sequence by unit tests plus the golden replays), so the crate contains zero `unsafe`. The `#[repr(i32)]`/`#[repr(C)]` attributes on `Key`, `Colour`, `Pixel`, `Miner`, `Timer`, and the game enums are gone too — nothing C-facing needs them. The C-style names are gone as well: every identifier is idiomatic snake_case and the crate has **zero `allow` attributes** (comments still cite the C original's names where that helps parity).

Note: `src/` is now **pure Rust** — no `.c`/`.h` files remain there. The complete original C/SDL2 implementation lives, buildable, in **`reference/c-original/`**: a snapshot of upstream `github.com/fawtytoo/JetSetWilly` at `783d7c1` (its HEAD when last synced; the older `db7fc50` snapshot is in git history), with its own `Makefile` (`make` there builds it with gcc + libSDL2 — no mixer). It is **not compiled by Cargo** and is reference only; see `reference/c-original/PROVENANCE.md`. The exact *as-transcribed* version of any ported module stays in git history (e.g. `git show <pre-port-commit>:src/robots.c`).

### `Game` — the world (read before touching `game.rs`)

`Game` is the owned world: `run()` and `replay::main()` each build one (`Game::new(seed, version, debug_item_count)`) and drive it through `Game::frame`, which calls the `dispatch.rs` handlers. Every field is plain — `rng`, `dispatch`, `miner`, `level`, `mode`, `lives`, `item_count`, `cheat_enabled`, `music`, `paused`, `pause_anim`, `inactivity_timer`, `frame`, `flash`, `score_items`, `clock_ticks`, `score_clock`, `timer`, `miner_willy_rope`, `miner_attr_split`, `input` (the current frame's `FrameInput`, filled by `Game::frame`), `quit_requested`, `version`, `debug_item_count` — with `level_border` as the `LEVEL_BORDER` const. There is **no `GAME_STATE` anymore** (OWNED-GAME-STATE complete; deleted in Phase 5, `5b905dd`). Orchestrators are methods on `Game` (or on the module's fx type, e.g. `game.robots.ticker(&game.miner, game.clock_ticks)`); leaves stay narrow free fns (`level: i32`, `flash: bool`, `&Miner` for the pure physics cores). Every piece of game state is a plain field on `Game`, including `loader_fx`, `codes`, `title_fx`, `gameover_fx`, `miner_fx`, `robots`, `rope`, `levels: Box<LevelsFx>`, and `video: Video` (OWNED-GAME-STATE Part 2, Phases 7-8, `84a6bb1`..`eb6f789`). The only remaining *mutable* process statics are audio's (`MIXER` Mutex shared with the audio thread, plus its `MUSIC_PLAYING`/`MUSIC_CLOCK` back-channel atomics); everything else is immutable data tables (including `SDL_KEYS`/`SDL_SCANCODES` in platform.rs) — there are no `thread_local!`s left (PLATFORM-SEAM, `3a8a3ff`).

**Historical sync model (deleted):** the port used to keep shared state in C-ABI globals and mirror it into `GAME_STATE` via two bridge functions — `sync_c_to_rust()` (globals → shadow) and `sync_rust_to_c()` (shadow → globals) — bracketing each Rust function that touched shared state. With every global dissolved they became no-ops and were removed. Old commits and memories that mention them describe that era.

**Borrow rule:** there is no lock left to re-take — `game` is `&mut Game`, so a re-entrant use is a compile error (E0499), not a runtime freeze. The one remaining trap is copying: `Miner` is `Clone` but **not** `Copy` (`fcc9a34`), so `let m = game.miner;` does not compile; the only deliberate copies are the respawn snapshot in `MinerFx::save`/`restore`, as explicit `.clone()` calls. The old `miner_air`/`miner_jump` atomic mirrors of `Miner.air`/`Miner.jump` are gone — `LevelsFx::tile_type` takes `air`/`jump` as parameters. The only `Mutex` left is `MIXER` in audio.rs (shared with the audio thread); locks are taken with `.lock().expect("<mutex> lock poisoned")` — bare `.unwrap()` is denied crate-wide.

### FFI Conventions

There is no FFI left in our code — the crate contains zero `unsafe`. SDL is used entirely through the `sdl3` crate's safe high-level API (`sdl3::init()`, `Sdl::video()/audio()/event_pump()`, `render::create_renderer` → `Canvas` + `Texture::with_lock`/`set_blend_mode`/`set_scale_mode`, `EventPump::poll_event` + `keyboard_state`, `AudioSubsystem::open_playback_stream` with an `AudioCallback` impl that pushes samples via `put_data_i16`, and `sdl3::timer::ticks()`/`delay()` — the crate generates the required `extern "C"` audio trampoline internally, so the only `unsafe` anywhere is inside the `sdl3` crate itself). See *SDL3 port notes* below for the behavior changes vs SDL2 that we pin explicitly. libc `rand`/`srand` is vendored in safe Rust in `src/rng.rs` (glibc's TYPE_3 generator; replay determinism is preserved because unit tests there pin reference vectors captured from the real libc `rand`, and the golden replays confirm it in-game).

Everything else is Rust-to-Rust and idiomatically named: there are no `allow` attributes anywhere in `src/`, and nothing is exported or called through a C ABI. When adding code, prefer safe Rust types at module boundaries.

### Graphics Model

- Internal 256×192 `videoPixel` array of `Pixel { ink: u8, flags: PixelFlags }` structs
- Per-pixel bit flags in `Pixel.flags: PixelFlags`: `B_LEVEL=1`, `B_ROBOT=2`, `B_WILLY=4` (private to `video.rs`; read via `video_pixel_has_willy`)
- Text uses embedded control bytes: `\x01` = set paper (next byte = index), `\x02` = set ink
- `TILE2PIXEL(t)` macro converts tile coordinates to pixel buffer offsets
- Output path: `Video` methods in `video.rs` write the pixel buffer and the 256×192 palette-index framebuffer (`game.video.framebuffer`, a `[u8]`). Once per frame `present_frame(&game.video, ..)` in `game_main.rs` converts the whole buffer to RGB on the SDL texture. The buffer persists across frames because the game only redraws pixels that change. The palette (`VIDEO_COLOUR`) is an immutable `static`, and the border is a palette index in `game.video` (`Video::set_border`).

### Audio Model

- `audio_output` is called from `game_main.rs`'s `AudioCallback` impl on SDL's audio thread (22050 Hz, stereo i16; SDL3 streams have no fixed buffer size — the callback fills the requested sample count and pushes it with `put_data_i16`). The audio thread paces itself by sample consumption, independent of the frame loop
- The mixer is a pure `Mixer` struct in `audio.rs` behind one `Mutex` (`MIXER`, shared with the SDL audio thread). Game code never touches it: it queues `AudioCommand`s on `Game.audio_cmds` (via `self.send_audio(..)`, or a `&mut audio_cmds` parameter in robots.rs's arrow movers), and `Game::frame` drains them into the mixer at each dispatch step boundary; back-channel reads (`self.audio_music_playing()` / `self.audio_music_clock()`) drain first, then load the `MUSIC_PLAYING`/`MUSIC_CLOCK` atomics — so reads see every command sent so far, exactly as the old synchronous calls did
- 8 channels: indices 0–2 are SFX slots, 3–7 are music channels
- Square wave oscillator: MSB of `phase` (u32) selects between two amplitude values
- Music scores are `&[i16]` slices with events encoded as `(channel | type, note, duration)` triplets; `EV_END` terminates and either loops (`MUS_PLAY`) or stops (`MUS_STOP`)
- SFX stereo position is the `pan` field of `AudioCommand::Sfx`/`WillySfx` (0 = left .. 256 = right; Willy's x for his sounds). C's `audioPanX` global was always set immediately before the call that read it, so the port passes it instead of storing it

### Frame pacing

`game_main.rs::run` throttles the main loop with a **wall-clock pacer** adapted from C's `System_StartFrame`: each iteration sets `frame_time = now + 1000` and spins on `sdl3::timer::delay(1)` until the millisecond clock (`sdl3::timer::ticks() * TICKRATE`, already u64 in SDL3) catches up — 60 iterations/second, one game tick each (`timer_set(&timer_frame, TICKRATE, TICKRATE)`). The arithmetic lives in pure fns (`pacer_should_wait`/`next_frame_time`) pinned by unit tests. **Deliberate deviation from C:** the original does `time += 1000` and accumulates a backlog after any loop stall, then bursts at full speed to catch up (e.g. after alt-tabbing out and back, when vsync blocks `present()` while unfocused — the music keeps playing because the audio thread is independent). We drop the backlog instead, so the game resumes at 60 Hz rather than fast-forwarding. The renderer still defaults to vsync for tear-free output (SDL3 has no `PRESENTVSYNC` flag; `create_renderer` enables it where supported), but **do not rely on vsync for timing**: many drivers/compositors (XWayland, Wayland, driver overrides) silently ignore it, and an earlier vsync-paced port ran the game many times too fast while the music stayed correct (fixed in `5b91ebb`).

### SDL3 port notes

The game moved from SDL2 (`sdl2` crate 0.38, system libsdl2 via pkg-config) to SDL3 (`sdl3` crate 0.22, `build-from-source-static`, SDL 3.4.x). Behavior changes vs SDL2 that we handle explicitly in `game_main.rs`:

- Alpha-format textures default to `BLENDMODE_BLEND` in SDL3 (SDL2: NONE). `present_frame` leaves the alpha byte untouched, so we set `BlendMode::None` on both textures — otherwise the game image vanishes and only the border color shows.
- New textures inherit the renderer's scale mode, which defaults to LINEAR in SDL3; the `SDL_RENDER_SCALE_QUALITY` hint is deprecated and ignored. We set `ScaleMode::Nearest` on both textures to keep the upscale pixel-crisp.
- `SDL_WINDOW_FULLSCREEN_DESKTOP` and the renderer flags (`accelerated`/`present_vsync`/`target_texture`) are gone; plain `fullscreen()` is borderless at desktop resolution and `create_renderer` picks accelerated+vsync by default.
- `SDL_GetTicks` is u64 in SDL3 (the old u32-wrap `Clock` accumulator is gone); audio specs have no fixed sample-buffer size — the `AudioCallback` fills whatever the stream requests.
- Held-key polling uses a parallel `SDL_SCANCODES` table (in `platform.rs`) because SDL3's keyboard state is scancode-indexed and the crate's keycode→scancode conversion is `unsafe` (the crate stays zero-`unsafe`).
- The `unsafe_textures` feature is enabled: without it `Texture<'r>` borrows its `TextureCreator`, which makes the renderer's textures unnameable in a struct field. With it `Texture` is a plain `'static` handle with no `Drop` impl — SDL frees the textures when the renderer is destroyed — and the `unsafe` this permits lives inside the `sdl3` crate, not ours.
- Joystick support (ported from upstream `69070b9`) uses the `JoystickSubsystem`: events enabled, first device opened at startup, later devices via `JoyDeviceAdded`. `JoyAxisMotion` on axis 0 beyond ±255 is left/right, any `JoyButtonDown` is fire (jump / start / a one-shot `Key::Else` input). The event→state mapping is the pure `map_joy_event` in `platform.rs`, pinned by unit tests; the state lives in `SdlPlatform::joy` (`Joy { left, right, fire }`) and is all-false under replay, so goldens are unaffected.
- Keycode *values* are unchanged from SDL2, so `map_keycode`'s arithmetic and the replay scripts are untouched — all golden hashes survived the migration byte-identical.

### Upstream parity — fawtytoo/JetSetWilly @ 783d7c1

`reference/c-original/` is synced to upstream `783d7c1` (HEAD at last sync). We audited everything between the old `db7fc50` snapshot and `783d7c1` against this port: most gameplay fixes were already in the port (rope cluster, miner movement/sprite fixes, pause rework, Shift-based level cheat, copy-protection default, palette, pan table, large font). Ported since the audit: `7c1aed3` (die level underflow), `941841d` (room-above transition), `a53b948`/`783d7c1` (lives animate with the music clock; gameover sprite), `69070b9` (joystick). Deliberately **not** ported:

- **All timing/vsync commits** — `90b5421` ("Rely on VSYNC alone"), `333eba0`, `a0b2283`, `34dfe4f`, `ae2451c`, `30ea641`, `f1881ec`, `119c332`, `82cea95`. Upstream HEAD paces the game solely via vsync, which runs unthrottled (fast Willy) wherever vsync is ignored; our wall-clock pacer (see *Frame pacing*) already does this correctly and is a deliberate deviation.
- `9433dcc` — self-admitted regression ("New level uses immediate drawing (regression)").
- `5729eb8` — SDL2 scale-quality hint; SDL3 side already pinned to `ScaleMode::Nearest`.
- Pure refactors/housekeeping: `static` keywords, renames, system.c→main.c merge, licence headers, data-table reformats (`92c0cc1`, `1d3fb33`, `6494cea`, `6c534d2`), VS/Debian/images/.gitkeep.

Deliberate deviations *beyond* upstream (not ports of any commit): the `--windowed`/`--items` dev flags (see *Build & Run*), and the window-manager key plus any chord containing it is swallowed in `SdlPlatform::next_input` via `swallow_keydown` (`game_main.rs`). Upstream lets every key reach the responder, where `Cheat_Disabled` calls `Game_Pause(0)` on any unrecognised input — so a stray Super press in fullscreen would unpause a paused game (and Super+Tab would toggle pause). The game has no binding for the GUI keys, so swallowing them loses nothing. Replay is unaffected: scripts can't name GUI keys. Also, live play snapshots held keys and joystick state once per frame after the full event drain (`SdlPlatform::poll_frame` → `FrameInput`), so a responder sees the frame's whole input set rather than a partially drained one — a within-frame-ordering-only delta, invisible to replay, whose script-derived snapshot the goldens pin.

### Lints

`CONVENTIONS.md` asks for code to pass `cargo clippy --all-targets --locked -- -D warnings`, which is exactly what CI runs (`--locked` keeps the committed `Cargo.lock` pin honoured locally too, so a bare clippy cannot quietly update it); the crate has been clean under that since `f807297`. There are no `static mut`s left, but if one ever reappears, beware `cargo clippy --fix`: its `deref_addrof` suggestion rewrites the `&mut *(&raw mut STATIC)` workaround into `&mut STATIC`, which the deny-by-default `static_mut_refs` lint rejects and breaks the build (`4e36bf1`).

The full `clippy::pedantic` group is deliberately not enforced (roadmap step 7, dropped at `4166639`): the curated deny-list below plus `-D warnings` covers the crate's real hazard classes, and blanket pedantic would tax deliberate design. Don't re-propose it without new evidence.

The crate is a bin crate (tests drive it via `CARGO_BIN_EXE_jetsetrusty`), so no item is reachable outside it: everything in `src/` is `pub(crate)`, enforced by `[lints.rust] unreachable_pub = "deny"` in `Cargo.toml` (`f219d8a`). The lint covers items but not `pub` fields, so a visibility sweep must also grep for leftover `pub ` — see `plans/PUB-VISIBILITY-SWEEP.md`.

Silent `as` casts are denied too: `[lints.clippy]` in `Cargo.toml` denies `cast_lossless`, `cast_possible_truncation`, `cast_possible_wrap`, and `cast_sign_loss`, so every remaining `as` in `src/` is a deliberate, lint-invisible stay (const-eval on literals, enum discriminant pins, masked lossless narrowing) — see `plans/NARROW-TYPES-RESIDUAL.md`. Bare `.unwrap()` is denied the same way (`unwrap_used = "deny"`): locks are taken with `.lock().expect("<mutex> lock poisoned")` and every other fallible call uses `.expect()` naming the invariant — see `plans/LOCK-EXPECT-MESSAGES.md`. The crate still has zero `#[allow]`/`#[expect]` attributes; fix casts by retyping, never by suppressing.

The crate is `cargo fmt --check` clean. The hand-aligned data tables (guardian graphics in `robots.rs`, music/SFX tables in `audio.rs`, and friends) are protected with `#[rustfmt::skip]`, so running `cargo fmt` is safe and will not rewrite them.

## Regression tests

`cargo test` runs `tests/replay.rs`: each `tests/scenarios/<name>.txt` is replayed headlessly with `jetsetrusty --replay` (`src/replay.rs`), and its per-frame video+audio hashes must match `tests/golden/<name>.hashes` exactly. The test reports the **first divergent frame** and whether the video, the audio, or both changed. Use this to prove a refactor is behaviour-preserving.

- **Inspect a frame:** `cargo run -- --replay tests/scenarios/play.txt --dump 301 /tmp/f.ppm` (any number of `--dump <frame> <file>`).
- **Intentional output change:** `UPDATE_GOLDEN=1 cargo test --test replay`, and say in the commit why the frames changed. The goldens record current behaviour, bugs included: they detect *change*, not correctness.
- **Script format** (documented at the top of `replay.rs`): `frames N`, optional `seed N`, then `<frame> <key> [<held frames>]` lines, plus `set` directives (`set item_count N`, `set level N`, `set lives N`, `set mode normal|maria|running|toilet`, `set miner X Y`) to script arbitrary game state. A press sends the keydown through the same `map_keycode()` as live play *and* counts as a held key in that frame's `FrameInput`.
- **Why audio is in lockstep:** the loader and title screens advance on `audio_music_playing`, which the audio sequencer updates. Replay therefore generates exactly `SAMPLERATE / TICKRATE` samples per frame instead of using the audio thread. Live play still depends on audio-thread timing there.
- **Replay-mode differences from live play:** no SDL at all (`ReplayPlatform`), a fixed RNG seed, and the loader's version string pinned to `1.0.0 replay` via `Game::new`'s version argument, since the real one carries the build date. Scenarios: `idle` (loader + code card), `title` (title screen + music), `play` (start a game, walk/jump/pick up an item, mute, pause, Top Landing, escape), `victory` (last item → Maria mode → running Willy → toilet flush → back to title), `death` (guardian collision → die animation → lives decrement → respawn), `gameover` (`set lives 0` + death → boot-kick GAME OVER → title), `rope` (rope grab/swing/climb in On the Roof), `conveyors` (conveyor belt carries Willy in The Bathroom), `cheat` (writetyper code word in First Landing, teleport via held level key + Enter, persistence across games), `harm` (dropped onto First Landing's spike tiles → tile-type death → respawn), `pause-level` (pause + `set level` while paused → the PausedDrawOnce once-draw path), `transitions` (ramp-climb room-above, right-edge room change, stairwell hole room-below), `fuzz` (seed-7 random left/right/space presses, generated from the snippet in `plans/REMAINING-GOLDEN-GAPS.md`; pins determinism under arbitrary input), `sweep-00..59` (the room sweep: one seeded fuzz replay for each of the 60 rooms — ROOMS.md's 0-based numbering — dropping Willy at the left edge of every room, generated by `scripts/gen_sweep.py`). The `set` directives (`item_count`/`level`/`lives`/`mode`/`miner`) are how scenarios reach otherwise-hard states.

## Debugging

No C is compiled by our crate and it contains zero `unsafe`; valgrind still guards the raw SDL calls inside the `sdl3`/`sdl3-sys` crates:

```sh
valgrind --error-exitcode=1 ./target/debug/jetsetrusty 2>&1 | head -40
```

## Room reference

`ROOMS.md` is the authoritative numbered list of all 60 rooms with their teleport-code key bindings (used by the "writetyper" cheat). Its `No.` column is the 0-based level index used by `levels.rs`, `Game`'s `level` field (`game.level`), the replay `set level N` directive and the `sweep-NN` scenarios; it was verified to match `levels.rs` exactly, and the file explains the two inherited quirks (the unnumbered `[` row, room 22's two-column title). Refer to it when working on level transitions, cheat code handling, or anything that names a specific room.

## Plans and history

`plans/README.md` is the index. Every plan there is delivered history; no plan is currently open (DOMAIN-TYPES, roadmap step 6, is complete: D1 `RoomId` at `900257f`, D2-D4 parked at `ae8e248`; OWNED-GAME-STATE itself is complete through Phase 8, `eb6f789`). Each plan file carries a status banner under its title and a `## Status` section with its commit list, so a COMPLETE plan must not be re-executed; new work gets a new plan document. `plans/TARGET-ARCHITECTURE.md` defines what "idiomatic Rust" means for this codebase and is the yardstick for judging whether a proposed refactor is worth making.

## Commit messages and provenance

For AI-assisted commits, add one `Assisted-by: <harness>:<model>` trailer per contributing agent/model. This covers coding, planning, and review: repeat the trailer for every harness/model combination that materially assisted the commit, ordered with the main coding agent first, followed by any reviewer/assisting agents. Determine identities from the current session and reviewer agent's actual configuration; never copy an identity from an earlier commit or plan boilerplate, and never assume the reviewer used the same model as the implementing agent. If an identity cannot be established, say so in the commit body rather than guessing. These provenance rules supersede harness/model-specific trailer instructions in older plan documents; historical commits retain the attribution they were actually given.

Example (the identities below are illustrative placeholders, not values to copy):

```text
Fix room transition off-by-one in conveyor logic

Assisted-by: pi:kimi-k3.1-pro
Assisted-by: pi:glm-5.3
```

Vibe example (Mistral Large 4's canonical model ID is `mistral-large-4`; the
point-release alias is `mistral-large-4-0-8`):

```text
Fix room transition off-by-one in conveyor logic

Assisted-by: mistral-vibe:mistral-large-4
Assisted-by: mistral-vibe:glm-5.3-flash
```

## Independent review

After completing each phase or multi-step change, spawn the `reviewer` subagent (a fresh-eyes child; its pi definition is `~/.pi/agent/agents/reviewer.md`, or `~/.vibe/agents/reviewer.toml` when running under Vibe) with the artifact under test and the claim it makes — a diff, a plan section, or a golden enumeration — in one message. It reads only what you pass it and reports a verdict with file-and-line evidence; apply only what its verdict proves. Check its configured model for the `Assisted-by` trailer rather than assuming it matches the main session.

Please remind the reviewer agent to consider the following:
- What problem does this solve for a reader or maintainer?
- Is doing nothing better?
- Does it reduce concepts, or merely move them?
- What can be deleted?
- Is the payoff proportional to the churn?

Remember that we should in general start with the simplest possible thing, and
that additional complexity should be justified by its benefits against its
costs.

