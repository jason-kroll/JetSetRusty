# TARGET: what "idiomatic Rust" means for this codebase

> **Living destination doc, not a plan.** Nothing here is queued work; it defines what "idiomatic" means so a refactor can be measured. *Status* at the bottom records what has been reached.

This is not a plan. It's the destination that the plans in `plans/` are
steps toward. It defines "idiomatic" concretely enough to measure, so a
refactor can be judged by whether it moves the code closer, not by
taste. Baseline numbers were measured at `b76a605`.

The project is a case study. The aim is a codebase that a Rust reviewer
would call exemplary, reached from a faithful C transliteration by
small, verified, behaviour-preserving steps, with the trail recorded in
`plans/` and in git. The journey is part of the deliverable.

---

## The central decision: behaviour parity yes, shape parity no

The port has two kinds of fidelity to the C original:

- **Behaviour parity:** same frames, same audio, same gameplay. This
  stays **mandatory**. The golden replays (per-frame video and audio
  hashes) pin it, every step must leave them byte-identical, and
  `UPDATE_GOLDEN=1` is never part of a refactor.
- **Shape parity:** each Rust function mirrors a C function, so you can
  diff them line by line. This is **given up, progressively**. Methods
  on owning types, a platform trait, audio message passing and domain
  newtypes all move the code's shape away from the C.

To keep the mapping discoverable after shape parity goes, cite the C
name in a comment where a Rust item descends from a C function (for
example `// C: Miner_Ticker`). Keep data tables in the C layout:
they're data, not shape.

## Principles

**1. One owner per piece of mutable state.** All game state lives in
an owned `Game` value. There are no mutable statics and no
`thread_local!`s for game state. The only exception is state that is
*genuinely* shared with another thread, and it is encapsulated in one
module (see principle 7).

*Why:* this is the rule the borrow checker is built around. Global
mutable state forces runtime checking (`Mutex`, atomics, `RefCell`) in
place of compile-time checking, and it makes the types claim sharing
that doesn't happen. See OWNED-GAME-STATE *Why*.

**2. Behaviour lives in methods on the type that owns the data.** Write
`impl Miner { fn step(&mut self, room: &Room, audio: &mut Audio) }`,
not `fn miner_ticker(game: &mut Game)`. `self` is the context, so
explicit passing mostly disappears. Free functions are for pure
helpers, such as the already-pure physics in miner.rs (`jump_step`,
`fall_step`, …).

*Why:* "pass `game` to every function" is C with a context pointer.
Idiomatic Rust is ownership-oriented, not "inject everything". The
narrow borrows (`&Room`, `&mut Audio`) appear only where one owner
lends to another, and they document the real data flow.

**3. Narrow borrows at the leaves.** A method takes the fields it
needs, not the whole world. `&mut Game` (or `&mut self` on `Game`)
appears only in the top-level orchestration: the frame step and the
screen state machine.

**4. Traits only at real seams.** The one real seam is the platform:
live SDL play versus headless replay. That becomes a trait with two
implementations, using static dispatch (generics), not `dyn`. Internal
game modules don't get traits: no `trait RobotService`, and no mocks of
game logic. Tests build a real `Game`.

*Why:* traits earn their keep where something actually varies. Traits
on everything is a Java/C# habit, and it buys indirection without
buying anything else.

**5. Immutable data stays static.** Level data, sprites, the music and
SFX tables, `JUMP_INFO` and the palette stay `static`/`const`.
Read-only globals are idiomatic. Only *mutable* globals are the
problem.

**6. Types carry meaning.** Domain values get domain types: newtypes
such as `RoomId`, `TileIndex` and `PixelPos`, plus enums instead of
magic numbers. Integer casts are confined to boundaries (indexing,
hardware-ish formats), and invariants live in types rather than in
`.expect("level 0..59")` at every use. This continues the NARROW-TYPES
plans.

*Why:* the 81 `try_from(..).expect(..)` today are mostly re-proving at
each use site an invariant that a type could carry once.

**7. Concurrency by message passing.** The audio thread owns the
mixer. The game sends it commands ("SFX X at pan P", "play score Y",
"pause") over a bounded queue. The few values the game reads back
(music playing, music clock) are published by the audio thread as
atomics, in one module. No `Mutex` is shared between the game and the
audio callback.

*Why:* a lock in a real-time audio callback can block it. "Share memory
by communicating" is the idiomatic shape. It also gives a clean
deterministic path for replay (see *Shape*).

**8. A deterministic core and an imperative shell.** The core (`Game`)
is deterministic given a seed and an input sequence. It has no SDL, no
wall clock and no thread timing. Everything nondeterministic lives in
the shell: the platform implementations, the frame pacer and the audio
device.

*Why:* this is what already makes the goldens possible. Making it
structural, instead of guarded by `REPLAY_MODE` flags, is the point of
the platform seam.

**9. Errors.** `Result` at I/O boundaries (SDL init, replay script
parsing, file dumps). `main` maps errors to an `ExitCode`. Panics are
only for violated internal invariants, with messages that name the
invariant (the current `expect` style). Type-level invariants
(principle 6) should make most of those panics unrepresentable.

## Shape

A sketch of the destination, not a spec. Names are illustrative.

```rust
// ---- core: deterministic, no SDL ----
pub(crate) struct Game {
    screen: Screen,       // the state machine (today's DISPATCH)
    room: Room,           // level data and tiles (today's LEVELS_FX + level)
    miner: Miner,
    robots: Robots,
    rope: Rope,
    video: Video,         // pixel buffer -> palette-index framebuffer
    audio: AudioOut,      // queued AudioCommands for this frame
    rng: GlibcRand,
    // ...the rest of today's GAME_STATE and per-module *Fx structs
}

impl Game {
    pub(crate) fn new(seed: u32, config: Config) -> Self;
    /// One tick: pending transition, responders, ticker, drawer.
    pub(crate) fn frame(&mut self, input: &FrameInput, audio: &AudioStatus);
    pub(crate) fn framebuffer(&self) -> &Framebuffer;
    pub(crate) fn drain_audio(&mut self) -> impl Iterator<Item = AudioCommand> + '_;
}

pub(crate) struct Mixer { /* synth state */ }      // pure: no thread, no SDL
impl Mixer {
    pub(crate) fn apply(&mut self, cmd: AudioCommand);
    pub(crate) fn render(&mut self, out: &mut [[i16; 2]]);
}

// ---- shell ----
pub(crate) trait Platform {
    fn poll_input(&mut self) -> FrameInput;   // events in order + held-key snapshot
    fn present(&mut self, fb: &Framebuffer, border: u8);
    fn audio(&mut self, cmds: impl Iterator<Item = AudioCommand>) -> AudioStatus;
}
// SdlPlatform:    window, event pump, joystick, pacer; the Mixer lives in the
//                 audio callback and gets commands through a bounded queue
// ReplayPlatform: scripted input; the Mixer is owned inline and renders a
//                 frame's samples in lockstep after each frame (as today)
```

Each module owns its type (`Miner` in miner.rs, `Robots` in robots.rs,
and so on), with private fields. `Game` *holds* them, and modules
interact through methods. That centralises ownership, not access (see
OWNED-GAME-STATE, *Answering the earlier rejection*).

## Non-goals

- **ECS.** At most eight guardians a room, plus one Willy and one rope.
  ECS pays off at thousands of heterogeneous entities. Here it would
  add machinery and erase the readable link to the original.
- **Functional purity or persistent data structures.** Mutation through
  `&mut` is idiomatic. The goal is single ownership, not immutability.
- **async.** There's nothing to await. The only concurrency is the
  audio callback.
- **Traits for testability.** Tests build a real `Game` (principle 4).
- **New dependencies for fashion.** Today the only dependency is
  `sdl3`. Add one only for something std can't reasonably do. For
  example, std's `sync_channel` is a fine first audio queue.
- **Gameplay changes.** The deliberate deviations already documented
  in AGENTS.md (pacer, GUI-key swallowing, dev flags) stay. Nothing
  new.

## Yardsticks (measured at `b76a605`)

Hard gates, kept true at every commit:

| yardstick | today |
|---|---|
| goldens byte-identical | yes (24 test fns; 73 scenario files incl. `sweep-00..59`) |
| `unsafe` in `src/` | 0 |
| `#[allow]` / `#[expect]` in `src/` | 0 |
| `cargo clippy --all-targets -- -D warnings` | clean |

Target yardsticks. These move toward their goal plan by plan:

| yardstick | today | target |
|---|---|---|
| `clippy::pedantic` (whole group) | 82 at `df8b903` (the 221 `unreadable_literal` sites were digit-grouped at `5e1010a`) | deliberately not enforced - see roadmap step 7 (dropped) |
| files with mutable statics / `thread_local!`s for state | 0 `thread_local!` in `src/` (since `e0030ad`); the only mutable process statics are audio.rs's `MIXER` Mutex + `MUSIC_PLAYING`/`MUSIC_CLOCK` atomics | 0 outside the platform shell; the audio back-channel atomics in one module |
| `GAME_STATE` | gone (deleted in Phase 5, `5b905dd`; was 17 atomics + 4 mutexes at `195c4cc`, 15 at `b76a605` after Phase 1 dissolved `input`/`audio_pan_x`) | gone |
| `Mutex` shared with the audio thread | 1 (`MIXER`, audio.rs) | kept at 1 by design: the SDL audio callback owns the mixer; game code only ever locks it for one batch-apply drain per step, never across a render (step 5) |
| `REPLAY_MODE`-style mode flags in game code | yes | 0 (platform trait) |

Trend metrics. These have no exact target, but they should fall as
types and methods take over (refreshed at `900257f`):

| metric | today |
|---|---|
| `pub(crate) fn` vs `impl` methods | 135 total (~27 free fns / ~108 methods after METHODS) |
| `i32` mentions | 315 |
| `.expect(` calls | 103 |
| `try_from` calls | 79 |

**About the pedantic count (decision record):** at `bd9788f` the
`clippy::pedantic` group reports 303 warnings: 221
`clippy::unreadable_literal` (the audio frequency table in audio.rs,
the glibc RNG constants and vectors in rng.rs, two FNV literals in
replay.rs), 43 `doc_markdown`, and ~39 one-line idiom fixes.

- **(2026-11-26, executed at `5e1010a`):** digit-group the 221
  `unreadable_literal` sites (`0x0018_4cbb`) rather than exempt the
  lint. Done as a standalone mechanical cleanup (clippy-suggestion-
  driven: 128 audio.rs `FREQUENCY_TABLE`, 91 rng.rs, 2 replay.rs FNV),
  not as part of enforcing pedantic; the goldens and rng unit vectors
  pin every value, so it was zero-risk. `df8b903` applied the rustfmt
  rewrap of the 7 over-width rng.rs vector lines.
- **(2026-11-27, at `4166639`): drop full pedantic enforcement (roadmap
  step 7).** Re-measured, 0 of the 303 catch bugs - the crate's real
  hazard classes (casts, `unwrap`, pub leaks) are already denied in
  `Cargo.toml` and gated by `-D warnings`; the rest is formatting,
  comment typography and opinion, and enforcing the group would force
  permanent exemptions on deliberate design
  (`struct_excessive_bools` on `Game`, `large_stack_arrays` on the
  framebuffer, `struct_field_names` on C-parity field names). A curated
  deny-list is the mainstream shape for a bin crate; blanket pedantic
  would make it atypical, not exemplary. No `Cargo.toml` change.

## Roadmap

The order is chosen because each step makes the next one easier.
Ownership comes first, because the seams and the types need an owner
to attach to.

1. **OWNED-GAME-STATE Part 1 (Phases 1-6) - done.** `GAME_STATE`
   became an owned `Game` and is deleted (`64511b7`, `e55b480`,
   `31c7977`, `e754746`, `d6ad51b`, `41d4504`, `3072402`, `fcc9a34`,
   `5b905dd`, `d369e20`); `Game` owns every field.
   The plan's
   free-function-with-`game`-parameter style is a deliberate
   *waypoint*: mechanical, small and verified. Converting
   `fn f(game: &mut Game)` into `impl Game { fn f(&mut self) }` later
   is a near-trivial rename.
2. **OWNED-GAME-STATE Part 2 (Phases 7-8) - done.** The per-module
   thread-locals and the video buffer are folded into `Game`
   (`84a6bb1`, `de61fb4`, `1dc6b41`, `79a105f`, `eb6f789`): every
   game-state thread-local lives on `Game` now; `thread_local!`
   remains only in the platform shell (game_main.rs) and the only
   `Mutex` is `AUDIO_STATE`.
3. **METHODS - done.** Behaviour moved onto owning types, module by
   module (plans/METHODS.md, phases M1-M6, `bdff85a` last): `impl Game`
   for the orchestrators (game.rs, miner.rs, and the screen handlers),
   `impl RobotsState`/`RopeState`/`LevelsFx`/fx-struct methods for the
   module state, dispatch `run_*` kept free (Rule C), pure leaves kept
   free (Rule D). `fn f(game: &mut Game)` no longer exists outside
   dispatch.rs; `game_frame` is `Game::frame`. Borrows narrowed at each
   leaf (principles 2-3).
4. **PLATFORM-SEAM - done.** The `Platform` trait with
   `SdlPlatform`/`ReplayPlatform` (plans/PLATFORM-SEAM.md, phases P1-P3,
   `3a8a3ff` last). Game code reads a per-frame `FrameInput` snapshot
   (one-shot events + held keys + joystick) stored on `Game` during
   `Game::frame`; `REPLAY_MODE`, `REPLAY_HELD`, `EVENT_PUMP`,
   `GAME_RUNNING` and the other thread-locals are gone - no
   `thread_local!` remains in src/. The held-keys question resolved as
   predicted: replay's per-frame snapshot matches exactly (goldens
   byte-identical); live play snapshots after the full event drain, a
   within-frame-ordering-only delta noted in AGENTS.md's deviations.
5. **AUDIO-MESSAGE-PASSING - done.** The `Mixer` is pure and receives
   `AudioCommand`s queued on `Game` (plans/AUDIO-MESSAGE-PASSING.md,
   phases A1-A2, `a17f852` last); the back-channel is the
   `MUSIC_PLAYING`/`MUSIC_CLOCK` atomics. Golden-safety came from
   draining the queue at every dispatch step boundary and before each
   back-channel read, which reproduces the old synchronous apply for
   both audited same-frame read-after-write sites. Historical audit
   notes kept below.
   - Golden-safe in principle for the rendered samples: replay renders
     a frame's samples after `game_frame` (replay.rs:279-290), so
     applying the frame's queued commands just before rendering is
     equivalent there. **Not** equivalent for the back-channel (see
     the audit result below).
   - **One audit is required.** Game logic reads `audio_music_playing`
     (loader.rs:60, title.rs:86, 122) and `audio_music_clock`
     (game.rs:661). A *same-frame* read after a command that changes
     those values would now see the old value. Find any such
     read-after-write before changing anything.
   - **Audit result (2026-11-26, reviewer-assess, corrected by
     reviewer-docs; line numbers as of that audit and since drifted):**
     two same-frame read-after-write sites are
     confirmed. (i) title.rs:226 (`do_title_init`, ticker step 4)
     starts the title music and the same frame's drawer reads
     `audio_music_playing` at title.rs:122 (step 5); title.rs:86 reads
     from the next frame. Step-boundary draining fixes this pair.
     (ii) game.rs:440 (`game_game_reset`) restarts the game music and
     game.rs:661 (`game_draw_lives`) reads `audio_music_clock`, both
     inside `game_start` (title.rs:58-59), i.e. within dispatch step 1
     itself, so step-boundary draining never orders them: that read
     must move a frame, or music commands must apply synchronously
     mid-step. Draining only before rendering would diverge the
     goldens in both cases. loader.rs:60 is safe: its read is at
     least one frame after loader.rs:102's write.
6. **DOMAIN-TYPES - complete (D1) at `900257f`.** Newtypes/enums for the
   domain values. D1 (`RoomId`, 0..=59) landed at `900257f`: the seven
   `level 0..59` expects fell (`.expect(` 110->103, `try_from(` 84->79).
   D2-D4 (`PaletteIndex`, `Note`/`Pan`, `TileSlot`) parked at `ae8e248`
   (see `plans/DOMAIN-TYPES.md`, *Scope decision*); the tile-cell and
   pixel domains stay `i32` by design.
7. **PEDANTIC - dropped (2026-11-27, at `4166639`).** Full
   `clippy::pedantic` enforcement was considered and rejected: at
   `bd9788f` all 303 warnings are formatting, typography or opinion
   with no correctness delta over the curated deny-list, and enforcing
   the group would tax deliberate design (see the decision record
   above). The one keeper - digit-grouping the 221
   `unreadable_literal` sites in the pinned tables - stays as a
   standalone cleanup, not a gate.

Each item becomes its own plan in `plans/` when it starts, with the
same discipline as the others: line anchors, gates and goldens after
every commit, a review after every phase, and `Assisted-by` trailers
per AGENTS.md.

## Status

Steps done: OWNED-GAME-STATE complete (Phases 1-8, `eb6f789` last) —
`GAME_STATE` is gone, the owned `Game` holds everything including the
video buffer, and the post-Phase-1 checkpoint is resolved (this
roadmap's step 1), decision recorded 2026-11-26. Step 3 (METHODS)
complete (`bdff85a` last): free fns taking `&mut Game` are gone except
dispatch.rs's `run_*`; behaviour lives on `impl Game` and the module
fx types. Step 4 (PLATFORM-SEAM) complete (`3a8a3ff` last): game code
reads a per-frame `FrameInput` from a `Platform` impl instead of
platform statics; no `thread_local!` remains. Step 5
(AUDIO-MESSAGE-PASSING) complete (`a17f852` last): the mixer is pure,
game code queues `AudioCommand`s, back-channel via atomics. Step 7
(PEDANTIC) was dropped at `4166639` (see step 7). Step 6
(DOMAIN-TYPES) is complete: D1 (`RoomId`) landed at `900257f`, D2-D4
parked at `ae8e248` (`plans/DOMAIN-TYPES.md`). The roadmap is fully
resolved - no open items.
