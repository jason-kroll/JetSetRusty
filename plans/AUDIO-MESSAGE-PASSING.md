# PLAN: audio message passing (AUDIO-MESSAGE-PASSING)

> **COMPLETE — roadmap step 5 of TARGET-ARCHITECTURE.md.** Written at
> `81bdb9f`, reviewed at `bfbca59`; delivered in phases A1-A3, listed
> in *Status*.

Task: make the mixer a pure struct that receives `AudioCommand`s, and
publish the back-channel (`music_playing`, `music_clock`) through atomics,
so game code never locks the mixer directly. Today game code calls
`audio_play`/`audio_music`/`audio_sfx`/`audio_willy_sfx`/
`audio_reduce_music_speed`, each of which locks the `AUDIO_STATE` Mutex and
mutates immediately; the back-channel is one atomic
(`AUDIO_MUSIC_PLAYING`, also written by the mixer itself at `EV_END`) plus
`audio_music_clock()`, which locks the mutex to read `music_clock`.

## Design

audio.rs:

- `struct Mixer` (renamed from `AudioState`) — pure: no statics inside,
  all methods take `&mut self`. `Mixer::apply(&mut self, cmd: AudioCommand)`
  contains exactly the bodies of today's command fns; `Mixer::render_frame`
  is today's `audio_output_frame`. In particular `apply(Music(..))`
  includes the trailing `audio_play(playing)` half (the `MUSIC_PLAYING`
  store and the `music_channels` update), not just `music_reset`.
- `enum AudioCommand { Play(bool), Music(MusicScore, bool), Sfx(Sfx, i32),
  WillySfx { note: i32, length: i32, pan: i32 }, ReduceMusicSpeed }`.
- Back-channel atomics: `MUSIC_PLAYING: AtomicBool` (today's
  `AUDIO_MUSIC_PLAYING`) and `MUSIC_CLOCK: AtomicI32`, written by
  `Mixer::apply` (reset/play) and `Mixer::render_frame` (`music_clock += 1`,
  `EV_END` end-event) and read by game code.
- One shared instance remains for live play (the SDL audio callback thread
  renders from it): `static MIXER: LazyLock<Mutex<Mixer>>` plus
  `pub(crate) fn apply_audio_cmds(cmds: &mut Vec<AudioCommand>)` (locks
  once, applies each) and `pub(crate) fn audio_output(buf)` (locks once,
  renders; unchanged semantics).

game side:

- `Game` gains `audio_cmds: Vec<AudioCommand>` and
  `fn send_audio(&mut self, cmd: AudioCommand)` (plain push, no lock) and
  `fn drain_audio(&mut self)` (= `apply_audio_cmds(&mut self.audio_cmds)`).
- Game-code send sites become `self.send_audio(AudioCommand::...)`:
  game.rs (audio_play x3, audio_music, audio_sfx), loader.rs, title.rs,
  die.rs, gameover.rs, miner.rs (x2), robots.rs (x2).
- Back-channel read sites become Game methods that drain first, then load
  the atomic: `self.audio_music_playing()` (loader.rs:60, title.rs:82,116)
  and `self.audio_music_clock()` (game.rs game_draw_lives). Draining before
  a read makes the read see every command sent so far — exactly today's
  synchronous semantics.
- `Game::frame` drains at each dispatch step boundary: after `run_pending`,
  after the responder loop, after `run_ticker`, after `run_drawer`.

## Golden safety (the audit from TARGET-ARCHITECTURE, re-verified)

- Rendered samples: in replay, `audio_output` runs after `Game::frame`
  returns; every command sent during frame N is drained by the final
  step-boundary drain (or earlier), so applying them before rendering sees
  the complete set — sample-identical. In live play the audio thread may
  render one buffer between a send and its drain — a sub-frame timing
  difference only, invisible to the goldens (replay is single-threaded
  lockstep).
- Back-channel read-after-write, the two confirmed sites:
  - (i) title.rs: `do_title_init` (ticker, step 4) sends
    `Music(Title, true)`; the same frame's drawer (step 5) reads
    `audio_music_playing`. With drains at step boundaries, the post-ticker
    drain applies the command before the drawer's drain-then-read → same
    value as today. (Reached via the gameover → title path, where the
    previous `audio_play(false)` makes the values differ.)
  - (ii) the `game_start` chain (title.rs `game_start`, called from
    `run_pending` step 1): `game_game_reset` sends `Music(Game, ..)` and
    `game_draw_status` → `game_draw_lives` reads `audio_music_clock` in the
    same step. The read drains first, so it applies the just-sent command
    → `music_clock == 0` as today. No read needs to move.
  - loader.rs:60's read is at least a frame after loader.rs:102's write —
    safe under any drain schedule.
- `MUSIC_CLOCK` as an atomic: `render_frame` does `fetch_add`, apply/reset
  stores 0 — same values as today in replay (single-threaded).

## Phases (one commit each, gates + reviewer after each)

| phase | scope | shape |
|---|---|---|
| A1 | audio.rs only | `Mixer` + `AudioCommand` + `apply` + atomics; existing free fns become thin wrappers over `static MIXER` applying one command immediately (behavior identical); game code untouched |
| A2 | game side + call sites | `Game.audio_cmds`/`send_audio`/`drain_audio`; `Game::frame` drains at the four step boundaries; send sites -> `self.send_audio(..)`; read sites -> draining Game methods; old free command/read fns deleted; `audio_init` folded into `Mixer::new()` (the `timer_sfx` setup moves there; the free `audio_init` fn is deleted) |
| A3 | docs | AGENTS.md audio model + module table, TARGET-ARCHITECTURE step 5, plans/README, this plan's Status |

## Gates and verification

- The four cargo gates after every commit; goldens byte-identical; never
  `UPDATE_GOLDEN=1`.
- After A2: game code contains no `AUDIO_STATE`/`Mutex` reference;
  `grep -rn "audio_" src/ --include="*.rs" | grep -v "^src/audio.rs"` shows
  only `self.send_audio(...)` / `self.audio_music_...()` / platform-side
  `audio_output`/`SAMPLERATE` uses in game_main.rs/replay.rs.
- End state: the only `Mutex` in src/ is audio.rs's `MIXER`; the only
  atomics are `MUSIC_PLAYING`/`MUSIC_CLOCK`; the mixer struct itself is pure.
- Reviewer after each phase, given the phase diff and this plan.

## Size estimate

| phase | files | risk |
|---|---|---|
| A1 | audio.rs | low (pure rename/repack, wrappers keep behavior) |
| A2 | game.rs, loader.rs, title.rs, die.rs, gameover.rs, miner.rs, robots.rs, replay.rs, game_main.rs | medium: the drain schedule is the golden-pinned part |
| A3 | 3 docs | - |

## Status

COMPLETE at `a17f852` (A2) + this docs commit. Phase commits, each gated
(fmt/clippy/test/build, goldens byte-identical) and reviewer-checked:

- A1 `6c3ecf9`: audio.rs — pure `Mixer` + `AudioCommand` + `apply` +
  `MUSIC_PLAYING`/`MUSIC_CLOCK` atomics; free fns kept as wrappers.
  reviewer-a1 ACCEPT.
- A2 `a17f852` (+ visibility nit `8e136bd`): Game-side command queue,
  step-boundary drains in `Game::frame`, drain-before-read back-channel,
  all call sites converted; old free fns deleted; `audio_init` folded
  into `Mixer::new`. reviewer-a2 ACCEPT, nit applied.
- A3 (this commit): docs only.

End state: the only `Mutex` in src/ is audio.rs's `MIXER`; the only
atomics are `MUSIC_PLAYING`/`MUSIC_CLOCK`; game code sends audio only by queuing onto
`Game.audio_cmds` (via `Game::send_audio`, or a `&mut audio_cmds`
parameter in robots.rs's arrow movers) and reads the back-channel via
the draining `Game::audio_music_playing`/`audio_music_clock`.
