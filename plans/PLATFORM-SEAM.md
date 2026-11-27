# PLAN: platform seam (PLATFORM-SEAM)

> **COMPLETE — roadmap step 4 of TARGET-ARCHITECTURE.md.** Written at
> `6988cee`, reviewed at `095786c`; delivered in phases P1-P4, listed
> in *Status*.

Task: remove the platform thread-locals/statics (`EVENT_PUMP`,
`REPLAY_HELD`, `REPLAY_MODE`, `JOY_STATE`, `JOYSTICK`, `JOY_SUBSYSTEM`,
`GAME_RUNNING`, `DEBUG_ITEM_COUNT`) and the `game_main` free fns
(`system_is_key`, `system_is_joy_*`, `system_get_event`, `do_quit`,
`game_running`, `build_version`, `set_replay_mode`, `set_replay_held`)
from game code. Game code learns about the outside world only through a
per-frame `FrameInput` value; the two entry points own a `Platform`
implementation each.

New code comments describe what the code does and why, not the history of
the migration.

## Design

`src/platform.rs` (new module; game code may import it, platforms live in
game_main.rs / replay.rs):

```rust
pub(crate) struct FrameInput {
    events: Vec<Key>,   // one-shot inputs this frame, drained in dispatch step 2
    held: [bool; 36],   // Key values 0..=35 (the poll-table range); others read false
    joy: Joy,           // left/right/fire snapshot for this frame
}
impl FrameInput {
    pub(crate) fn empty() -> Self            // tests
    pub(crate) fn next_event(&mut self) -> Option<Key>
    pub(crate) fn is_held(&self, key: Key) -> bool
    pub(crate) fn joy_left/right/fire(&self) -> bool
}

pub(crate) trait Platform {
    fn poll_frame(&mut self) -> FrameInput;   // drain events, snapshot held+joy
    fn running(&self) -> bool;                // false after a quit request
    fn present(&mut self, video: &Video);     // no-op for replay
}
```

Also moved into platform.rs (pure data/fns both platforms share):
`SDL_KEYS`, `SDL_SCANCODES`, `keycode_i32`, `map_keycode`, and
`map_joy_event`/`JoyEvent`/`JoyState` -> renamed `Joy`. `TICKRATE` moves
to common.rs; `SAMPLERATE` moves to audio.rs.

`Game` gains plain fields: `input: FrameInput` (the current frame's
snapshot, read mid-frame by responders/tickers), `quit_requested: bool`,
`version: &'static str`, `debug_item_count: i32`.
`Game::new(seed, version, debug_item_count)`.
`Game::frame(&mut self, timer_flash: &mut Timer, input: FrameInput)`
stores the input in `self.input`, then runs the same four dispatch steps,
draining `self.input.next_event()` in step 2 (Key::None filtered as
today). `Game::request_quit()` sets `quit_requested`.

Game-code call-site changes:

- miner.rs: `system_is_key(K)` -> `self.input.is_held(K)`,
  `system_is_joy_left()` -> `self.input.joy_left()` etc.
- cheat.rs: `system_is_key(..)` -> `self.input.is_held(..)`
- title.rs: `system_is_joy_fire()` -> `self.input.joy_fire()`,
  `do_quit()` -> `self.request_quit()`,
  `DEBUG_ITEM_COUNT.load(..)` -> `self.debug_item_count`
- codes.rs: `CodesState::do_codes_responder` takes an extra
  `quit_requested: &mut bool` param (like its `dispatch`/`rng`/`video`
  params) and sets it instead of calling `do_quit()`;
  `Game::do_codes_responder` passes `&mut self.quit_requested` (disjoint
  fields). title.rs's `do_title_responder` is already `impl Game`, so it
  calls `self.request_quit()` directly
- loader.rs: `build_version()` -> `self.version`

Replay builds `FrameInput` directly from the script: events =
`map_keycode(sym)` for presses with `p.frame == frame` (script order);
held = presses active this frame, sym -> Key via the inverse of
`SDL_KEYS` (injective on 0..=35, so the inverse is well-defined), which
is exactly what today's `sym`-membership check in `system_is_key`
computes. Goldens must stay byte-identical.

Live play builds it in `SdlPlatform::poll_frame`: drain all pending SDL
events into `events` (Quit sets `running = false` and pushes `Key::None`;
joystick events update the joy state and push their one-shot), then
snapshot `held[k] = keyboard_state.is_scancode_pressed(SDL_SCANCODES[k])`
and the joy flags. Deliberate, acceptable live-only deviation: held keys
are snapshotted after the whole event queue is drained rather than read
live mid-step, so a responder sees this frame's full held set instead of
a partially drained one. Replay is unaffected (its snapshot is per frame
already, and the goldens pin it). Note this in AGENTS.md's deviations.

## Phases (one commit each, gates + reviewer after each)

| phase | scope | shape |
|---|---|---|
| P1 | platform.rs types + key tables; Game fields; `Game::frame(input)`; game-code call sites; both entry points build FrameInput (game_main via a local helper, replay directly); delete REPLAY_MODE/REPLAY_HELD and the game_main input fns from game code's imports | seam lands, thread-locals still exist in game_main |
| P2 | `SdlPlatform` struct in game_main.rs owning event pump, joystick, canvas/textures, running flag; implements Platform; run() slims to init + loop; delete the thread_local! block and GAME_RUNNING | live platform |
| P3 | `ReplayPlatform` in replay.rs implements Platform; replay::main drives through it | replay platform |
| P4 | docs: AGENTS.md module table + deviations note, TARGET-ARCHITECTURE step 4, plans/README, this plan's Status | docs |

## Gates and verification

- The four cargo gates after every commit; goldens byte-identical; never
  `UPDATE_GOLDEN=1`.
- After P1, no game module imports `game_main`; the only permitted
  references are `src/main.rs` (binary entry) and the two `Platform`
  impls: `grep -rn "game_main::" src/ | grep -v "^src/game_main.rs\|^src/replay.rs\|^src/main.rs"`
  must be empty.
- End state: no `thread_local!` at all after P2; `static` only immutable
  tables plus AUDIO_STATE's `Mutex` in audio.rs (the audio thread's mixer
  state, published via the audio atomics per TARGET-ARCHITECTURE step 5);
  no `AtomicBool` input/quit flags in game code.
- `Game::new` call sites: game_main.rs, replay.rs:211, dispatch.rs tests
  (x4), game.rs test (x1) — all updated to the 3-arg form.
- Reviewer after each phase, given the phase diff and this plan.

## Size estimate

| phase | files | risk |
|---|---|---|
| P1 | platform.rs (new), game.rs, miner.rs, cheat.rs, title.rs, codes.rs, loader.rs, game_main.rs, replay.rs, dispatch.rs tests, game.rs tests | medium: held-key snapshot equivalence is the golden-pinned part |
| P2 | game_main.rs | low-medium: big move of SDL state into a struct |
| P3 | replay.rs | low |
| P4 | 3 docs | - |

## Status

COMPLETE at `3a8a3ff` (P3) + this docs commit. Phase commits, each gated
(fmt/clippy/test/build, goldens byte-identical) and reviewer-checked:

- P1 `54e28dc` (+ TICKRATE dedup `5c13732`): platform.rs types + key
  tables; Game fields input/quit_requested/version/debug_item_count;
  Game::frame takes FrameInput; game-code call sites. reviewer-p1
  ACCEPT-WITH-CHANGES, applied.
- P2 `e0030ad` (+ Cargo.toml comment fix `bab85e8`): SdlPlatform owns
  all SDL state and implements Platform; thread_locals and GAME_RUNNING
  deleted; unsafe_textures feature. reviewer-ps-p2 ACCEPT-WITH-CHANGES,
  applied.
- P3 `3a8a3ff`: ReplayPlatform implements Platform; replay loop drives
  through the trait.
- P4 (this commit): docs only.

End state: no `thread_local!` anywhere in src/; the only `Mutex` is
AUDIO_STATE and the only atomics are audio's back-channel flags; game
code learns about the outside world only through FrameInput; the only
references to game_main are main.rs's entry call and the two Platform
impls.
