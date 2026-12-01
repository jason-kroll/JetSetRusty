//! Gameplay state and per-frame orchestration
//!
//! The original ZX Spectrum had a memory-efficient color implementation: a
//! one-bit pixel bitmap was paired with separate color attributes for 8x8
//! cells. The C implementation from which this port is derived uses per-pixel
//! palette indices, thereby dodging an obvious flaw in this scheme (what
//! happens when a character of color A lands on a square of color B?). But
//! still, what a crazy color scheme! See `docs/README.md` for details.
//!
//! The [`Game` struct](crate::game::Game) represents the game state (surprise!)
//! Major aspects of state:
//! - Current screen and pending transitions
//! - Current room and mutable level state
//! - Willy, guardians, and rope
//! - Clocks, score, and lives
//! - Video and queued audio commands
//! - Per-screen effects
//!
//! Misc aspects include whether the cheat is enabled, input handling, the
//! random number generator, etc.
//!
//! The other major stateful things to keep an eye on include:
//! - [`RobotsState`]
//! - [`LevelsFx`]
//! - [`RopeState`]
//! - [`Video`]
//!
//! dispatch.rs handles high-level screen transitions
//! SDL and wall-clock timing are kept outside of our internal deterministic world

use crate::audio::{AudioCommand, MusicScore, Sfx, apply_audio_cmds, music_clock, music_playing};
use crate::levels::{LevelsFx, level_dir};
use crate::misc::Timer;
use crate::rng::GlibcRand;
use crate::video::{CHAR_HEIGHT, CHAR_WIDTH, Video};

use crate::common::{Key, RoomId, TICKRATE, WIDTH};

use crate::cheat::CheatHandler;
use crate::codes::CodesState;
use crate::dispatch::{Dispatch, GameOverPhase, GamePhase, Pending, Screen, TitlePhase};
use crate::gameover::GameOverFx;

use crate::loader::LoaderFx;
use crate::miner::{MinerFx, miner_draw_sprite};
use crate::misc::{timer_set, timer_update};
use crate::platform::FrameInput;
use crate::robots::RobotsState;
use crate::rope::RopeState;
use crate::title::TitleFx;

/// `LIVES` is the y coordinate of the little marching Willys
pub(crate) const LIVES: usize = (18 * CHAR_HEIGHT + CHAR_HEIGHT / 2) * WIDTH as usize + 4;

/// `STATUS` shows us item count and the clock time
pub(crate) const STATUS: usize = 21 * CHAR_HEIGHT + CHAR_HEIGHT / 2;

/// Width of a life sprite, and also the spacing between adjacent edge-to-edge
/// life sprites: Willy is 16 pixels wide, twice an 8-pixel character width.
pub(crate) const LIFE_SPRITE_WIDTH: usize = 2 * CHAR_WIDTH;

// Level constants (ROOMS.md's 0-based room indices, as RoomId)
pub(crate) const THEDRIVE: RoomId = RoomId::from_index(4);
pub(crate) const QUIRKAFLEEG: RoomId = RoomId::from_index(16);
pub(crate) const ONTHEROOF: RoomId = RoomId::from_index(18);
pub(crate) const COLDSTORE: RoomId = RoomId::from_index(25);
pub(crate) const FIRSTLANDING: RoomId = RoomId::from_index(28);
pub(crate) const NIGHTMAREROOM: RoomId = RoomId::from_index(29);
pub(crate) const SWIMMINGPOOL: RoomId = RoomId::from_index(31);
pub(crate) const THEBATHROOM: RoomId = RoomId::from_index(33);
pub(crate) const MASTERBEDROOM: RoomId = RoomId::from_index(35);
pub(crate) const THEBEACH: RoomId = RoomId::from_index(57);

// life ink colors for drawing lives (red, green, yellow, blue, magenta, light blue, white)
const LIFE_INK: [u8; 7] = [0x2, 0x4, 0x6, 0x1, 0x3, 0x5, 0x7];

// Probably a lot of functions go here!
// Enums (from state.h)
//
// The derived PartialOrd is the C enum's declaration order
// (GM_NORMAL < GM_MARIA < GM_RUNNING < GM_TOILET) — what the original's
// `gameMode < GM_RUNNING` integer comparisons meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd)]
pub(crate) enum GameMode {
    Normal = 0,
    Maria,
    Running,
    Toilet,
}

// GameMode is now a plain field on Game (Phase 4a); the u8 encoding and its
// from_u8 guard went with the atomic.

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Direction {
    Above = 0,
    Right,
    Below,
    Left,
}

// Willy's facing (C's D_RIGHT/D_LEFT). The #[default] lands on Right so
// Miner's derived Default stays zero-diff (D_RIGHT was 0). Not Direction:
// that enum's Right/Left are 1/3, while the sprite packing needs 0/1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Facing {
    #[default]
    Right,
    Left,
}

impl Facing {
    // Offset into the 8-row facing half of MINER_SPRITE for a walk frame:
    // reproduces the old (dir << 2) packing with D_RIGHT=0/D_LEFT=1.
    pub(crate) fn sprite_row(self, frame: usize) -> usize {
        match self {
            Facing::Right => frame,
            Facing::Left => 4 + frame,
        }
    }
}

// miner struct (from state.h). Clone but NOT Copy since OWNED-GAME-STATE
// Phase 5: a by-value read of game.miner used to compile silently (Miner
// was Copy) and fork the source of truth; without Copy it is a compile
// error, and the two deliberate copies (MinerFx::save/restore) are
// explicit .clone() calls.
#[derive(Clone, Debug, Default)]
pub(crate) struct Miner {
    // Initialize to all zeros w/ Default
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) tile: i32,
    pub(crate) align: i32,
    pub(crate) frame: i32,
    pub(crate) dir: Facing,
    pub(crate) moving: bool,
    pub(crate) air: i32,
    pub(crate) jump: i32,
}

/// The owned world (plans/OWNED-GAME-STATE.md). Phases 2-5 moved every
/// piece of GAME_STATE's shared state in (rng, dispatch, scalars, clocks,
/// the Willy-adjacent atomics, and finally the miner); Part 2 (Phases
/// 7-8) folds in the remaining per-module thread-locals and the video
/// buffer.
pub(crate) struct Game {
    pub(crate) rng: GlibcRand,
    pub(crate) dispatch: Dispatch,
    // Scalar game flow (Phase 4a): plain types, same widths as the old
    // atomics; initial values reproduce the old global initializer.
    pub(crate) level: RoomId,
    pub(crate) mode: GameMode,
    pub(crate) lives: i8,
    pub(crate) item_count: i32,
    pub(crate) cheat_enabled: bool,
    pub(crate) music: bool,
    pub(crate) paused: bool,
    pub(crate) pause_anim: u8,
    pub(crate) inactivity_timer: i32,
    pub(crate) frame: bool,
    pub(crate) flash: bool,
    pub(crate) score_items: u8,
    // Clocks (Phase 4b): plain values now, the Mutex wrappers are gone.
    pub(crate) clock_ticks: i32,
    pub(crate) score_clock: ClockTime,
    pub(crate) timer: Timer,
    // Willy-adjacent (Phase 4c).
    pub(crate) miner_willy_rope: i32,
    pub(crate) miner_attr_split: i32,
    // Willy himself (Phase 5): a plain field now, the Mutex is gone.
    pub(crate) miner: Miner,
    // Phase 7a: the former scalar thread-locals and fn-local static.
    // clock_redraw was the DO_CLOCK_UPDATE fn-pointer slot: set when the
    // clock display needs a redraw, cleared by do_draw_clock after drawing.
    pub(crate) clock_redraw: bool,

    // die_level is the countdown of Willy's death-color animation. die_level
    // decrements from 15 to 0, and the color index (palette) is calculated by
    // right-shifting (>> 1) the bits so we get the first 8 colors in the
    // palette (each one twice: 7, 7, 6, 6, ..., 0, 0).
    pub(crate) die_level: u8,

    // Cheat-code progress (C's cheatPos): a process-lifetime static in C,
    // never reset per game, so it lives on Game and game_game_reset must
    // not touch it. The `cheat` golden pins cheat_enabled's persistence
    // across games; it never re-reads cheat_pos once the word completes.
    pub(crate) cheat_pos: usize,
    // Phase 7b: the per-screen thread-locals. Each type stays in its own
    // module with private fields; Game just holds the value.
    pub(crate) loader_fx: LoaderFx,
    pub(crate) codes: CodesState,
    pub(crate) title_fx: TitleFx,
    pub(crate) gameover_fx: GameOverFx,
    // Phase 7c: the gameplay thread-locals, types still owned by their
    // modules with private fields.
    pub(crate) miner_fx: MinerFx,
    pub(crate) robots: RobotsState,
    pub(crate) rope: RopeState,
    // Phase 7d: the level state (a full copy of all 60 rooms), boxed so a
    // by-value Game on a test thread's 2 MiB stack stays safe.
    pub(crate) levels: Box<LevelsFx>,
    pub(crate) video: Video,
    // The current frame's input snapshot, filled by Game::frame from the
    // platform; read mid-frame by responders and tickers (held keys,
    // joystick). The platform itself is not stored - only this plain data.
    pub(crate) input: FrameInput,
    // Set by request_quit (in-game Escape / wrong code); the entry-point
    // loop watches it alongside Platform::running.
    pub(crate) quit_requested: bool,
    // Shown on the loader screen; replay pins it so frame hashes are stable.
    pub(crate) version: &'static str,
    // `--items N` debug override for the remaining-item count at game
    // start (negative = unset).
    pub(crate) debug_item_count: i32,
    // Audio commands queued this frame; drained into the mixer at dispatch
    // step boundaries (and before back-channel reads) by drain_audio.
    pub(crate) audio_cmds: Vec<AudioCommand>,
}

impl Game {
    pub(crate) fn new(seed: u32, version: &'static str, debug_item_count: i32) -> Self {
        // GlibcRand::new() seeds itself to 1 (glibc's rand-before-srand
        // rule); reseed exactly as the old seed_rng did, so a given seed
        // lands the generator in the same state as before.
        let mut rng = GlibcRand::new();
        rng.srand(seed);
        Self {
            rng,
            // The boot queue: the queued loader enter is what starts the game.
            dispatch: Dispatch::new(),
            level: RoomId::from_index(0), // C initial gameLevel = 0
            mode: GameMode::Normal,
            lives: 7,
            item_count: 0,
            cheat_enabled: false,
            // C: `int gameMusic = MUS_PLAY;` (music on by default).
            music: true,
            paused: false,
            pause_anim: 0,
            inactivity_timer: 0,
            frame: false,
            flash: false,
            score_items: 0,
            clock_ticks: 0,
            score_clock: ClockTime::default(), // 7:00 AM
            timer: Timer::default(),
            miner_willy_rope: 0,
            miner_attr_split: 6,
            miner: Miner::default(),
            clock_redraw: false,
            die_level: 0,
            cheat_pos: 0,
            loader_fx: LoaderFx::new(),
            codes: CodesState::new(),
            title_fx: TitleFx::new(),
            gameover_fx: GameOverFx::new(),
            miner_fx: MinerFx::new(),
            robots: RobotsState::new(),
            rope: RopeState::new(),
            levels: Box::new(LevelsFx::new()),
            video: Video::new(),
            input: FrameInput::empty(),
            quit_requested: false,
            version,
            debug_item_count,
            audio_cmds: Vec::new(),
        }
    }

    /// Queue an audio command; applied at the next drain point.
    pub(crate) fn send_audio(&mut self, cmd: AudioCommand) {
        self.audio_cmds.push(cmd);
    }

    /// Apply all queued audio commands to the mixer (one lock for the batch).
    pub(crate) fn drain_audio(&mut self) {
        apply_audio_cmds(&mut self.audio_cmds);
    }

    /// Back-channel reads drain pending commands first, so they see every
    /// command sent so far (the same values the old synchronous calls saw).
    pub(crate) fn audio_music_playing(&mut self) -> bool {
        self.drain_audio();
        music_playing()
    }

    pub(crate) fn audio_music_clock(&mut self) -> i32 {
        self.drain_audio();
        music_clock()
    }

    /// In-game quit request (Escape on title/codes, second wrong code):
    /// the entry-point loop exits on this flag.
    pub(crate) fn request_quit(&mut self) {
        self.quit_requested = true;
    }
}

/// The status-bar clock — C's `gameScoreClock[3]` (minutes, hours, am/pm)
/// with named fields. Defaults to 7:00 AM.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ClockTime {
    minute: u8,
    hour: u8,
    pm: bool,
}

impl Default for ClockTime {
    fn default() -> Self {
        Self {
            minute: 0,
            hour: 7,
            pm: false, // 7:00 AM
        }
    }
}

impl ClockTime {
    /// Advance one game minute, C's ClockTicker inner logic. Returns true on
    /// the pm→am flip (12 hours elapsed) — the caller queues game over from
    /// it while still below Maria mode.
    fn tick_minute(&mut self) -> bool {
        self.minute += 1;
        let mut flipped_to_am = false;
        if self.minute == 60 {
            self.minute = 0;
            self.hour += 1;
            if self.hour == 12 {
                self.pm = !self.pm;
                flipped_to_am = !self.pm;
            } else if self.hour == 13 {
                self.hour = 1;
            }
        }
        flipped_to_am
    }
}

// Per-room border colour, indexed by level. Was the `levelBorder` C global (in
// state.c, then cglobals.rs); now a plain const — never mutated at runtime.
const LEVEL_BORDER: [i32; 60] = [
    5, 4, 6, 2, 3, 1, 2, 1, 4, 2, //
    2, 4, 6, 5, 1, 3, 2, 1, 2, 1, //
    2, 1, 4, 4, 1, 1, 5, 2, 3, 2, //
    2, 2, 2, 2, 1, 1, 5, 6, 2, 2, //
    1, 1, 2, 5, 3, 4, 1, 2, 4, 5, //
    5, 2, 1, 2, 5, 1, 2, 2, 5, 5, //
];

// Game functions
impl Game {
    // Runs exactly once as the Game(Init) phase's ticker: it sets up the room,
    // then moves the phase to Play (or PausedDrawOnce when paused).
    pub(crate) fn game_init_room(&mut self) {
        self.levels.init(&mut self.video, self.level);
        self.robots.init(self.level, self.mode == GameMode::Maria);
        self.rope.init(self.level);

        // self.video.set_border(levelBorder[gameLevel])
        let border_value = LEVEL_BORDER[self.level.index()];
        self.video
            .set_border(u8::try_from(border_value).expect("border palette index"));

        self.miner_fx.save(&self.miner, self.level);

        self.miner_attr_split = 6;
        if self.level == SWIMMINGPOOL {
            self.miner_attr_split = 5; // willy goes blue when underwater
        }

        // Timer
        timer_set(&mut self.timer, 12, TICKRATE);
        self.frame = true;
        self.inactivity_timer = 0;
        self.miner_willy_rope = 0;

        // Phase: PausedDrawOnce when paused (the drawer runs once, then clears),
        // Play otherwise.
        if self.paused {
            self.dispatch
                .set_screen(Screen::Game(GamePhase::PausedDrawOnce));
        } else {
            self.dispatch.set_screen(Screen::Game(GamePhase::Play));
        }
    }
}

/// The pause screen's attract animation wraps every 16*5 frames — C's
/// `gamePaused == 16 * 5` test on the old triple-duty counter.
const PAUSE_ANIM_WRAP: u8 = 16 * 5;

impl Game {
    pub(crate) fn game_pause(&mut self, paused: bool) {
        if self.paused == paused || self.mode >= GameMode::Running {
            return;
        }

        self.paused = paused;
        // The anim counter mirrors the old single int: 1 when pausing, cleared
        // on unpause (only the Pause-phase ticker advances it).
        self.pause_anim = u8::from(paused);

        if self.paused {
            if self.cheat_enabled {
                self.dispatch
                    .set_screen(Screen::Game(GamePhase::PauseCheat));
            } else {
                self.dispatch.set_screen(Screen::Game(GamePhase::Pause));
            }
            self.send_audio(AudioCommand::Play(false));
        } else {
            self.dispatch.set_screen(Screen::Game(GamePhase::Play));
            self.send_audio(AudioCommand::Play(self.music));

            self.inactivity_timer = 0;
            // Original: `if (cheatEnabled == 0)`. Redraw the status band on unpause
            // when NOT cheating — do_pause_drawer's video_cycle_colours has been
            // cycling the ink of every pixel in the buffer, and the level playfield
            // recovers because it's repainted every frame, but the status/lives band
            // is only painted here. Without this redraw it keeps the last cycled
            // colour. (The condition was inverted, so it never fired in normal play.)
            if !self.cheat_enabled {
                self.game_draw_status();
                let border_value = LEVEL_BORDER[self.level.index()];
                self.video
                    .set_border(u8::try_from(border_value).expect("border palette index"));
            }
        }
    }

    pub(crate) fn do_game_responder(&mut self, key: Key) {
        self.inactivity_timer = 0;

        match key {
            Key::Pause => self.game_pause(!self.paused),
            Key::Mute => {
                let new_music = !self.music;
                self.music = new_music;
                self.send_audio(AudioCommand::Play(new_music));
            }
            Key::Escape => self
                .dispatch
                .queue_pending(Pending::Enter(Screen::Title(TitlePhase::Init))),
            _ => match self.cheat_handler() {
                CheatHandler::LevelSelect => self.cheat_level_select(),
                CheatHandler::CodeEntry => self.cheat_code_entry(key),
            },
        }
    }

    pub(crate) fn do_game_drawer(&mut self) {
        if !self.frame {
            return;
        }

        // Matches the C original's DoGameDrawer order: level and robots (including
        // the flushing toilet) are drawn in GM_TOILET mode; only miner/rope/clock
        // are skipped, so Willy visibly disappears into the toilet during the flush.
        self.levels.drawer(&mut self.video, self.flash);
        self.robots.drawer(&mut self.video);

        if self.music {
            self.game_draw_lives();
        }

        if self.mode == GameMode::Toilet {
            return;
        }

        // Miner and rope draw passes read self.miner directly now (Phase 5:
        // the miner is a plain field, no lock).
        self.miner_drawer();
        self.rope.draw(
            &mut self.miner,
            &mut self.miner_willy_rope,
            &mut self.video,
            self.level,
        );

        if self.clock_redraw {
            self.do_draw_clock();
        }
    }
}

// Slot offsets inside the clock status string — each paper/ink control
// pair costs two bytes, so the glyph slots the ticker rewrites sit at fixed
// offsets: [4/7] hour tens/ones, [13/16] minute tens/ones, [19] the am/pm
// marker.
const CLOCK_HOUR_TENS_SLOT: usize = 4;
const CLOCK_HOUR_ONES_SLOT: usize = 7;
const CLOCK_MINUTE_TENS_SLOT: usize = 13;
const CLOCK_MINUTE_ONES_SLOT: usize = 16;
const CLOCK_AM_PM_SLOT: usize = 19;

impl Game {
    pub(crate) fn do_draw_clock(&mut self) {
        let mut text: Vec<u8> = vec![
            0x1, 0x0, 0x2, 0x7, b' ', 0x2, 0x6, b' ', 0x2, 0x5, b':', 0x2, 0x4, b' ', 0x2, 0x3,
            b' ', 0x2, 0x2, b' ', 0x2, 0x1, b'm', 0,
        ];

        let score_clock = self.score_clock;

        text[CLOCK_AM_PM_SLOT] = if score_clock.pm { b'p' } else { b'a' };
        text[CLOCK_MINUTE_ONES_SLOT] = (score_clock.minute % 10) + b'0';
        text[CLOCK_MINUTE_TENS_SLOT] = (score_clock.minute / 10) + b'0';
        text[CLOCK_HOUR_ONES_SLOT] = (score_clock.hour % 10) + b'0';
        if score_clock.hour > 9 {
            text[CLOCK_HOUR_TENS_SLOT] = (score_clock.hour / 10) + b'0';
        }

        self.video.write_large(
            WIDTH - 60,
            i32::try_from(STATUS).expect("STATUS fits i32"),
            &text[..],
        );
        self.clock_redraw = false;
    }

    pub(crate) fn do_pause_ticker(&mut self) {
        // Plain RMW: read the old value, increment, compare the old (atomic
        // fetch_add returned the pre-increment value too).
        let old_anim = self.pause_anim;
        self.pause_anim += 1;
        if old_anim == PAUSE_ANIM_WRAP {
            self.pause_anim = 1;
        }
    }

    pub(crate) fn do_pause_drawer(&mut self) {
        if self.pause_anim == PAUSE_ANIM_WRAP {
            self.levels.set_border(&mut self.video);
            self.video.cycle_colours();
        }
    }

    pub(crate) fn game_game_reset(&mut self) {
        // gameScoreItems = 0
        self.score_items = 0;

        // gameScoreClock[0] = 0; gameScoreClock[1] = 7; gameScoreClock[2] = 0
        self.score_clock = ClockTime::default();

        // DoClockUpdate = do_draw_clock
        self.clock_redraw = true;

        // gameClockTicks = 0
        self.clock_ticks = 0;

        // gamePaused = 0 (both halves of the old combined int, for exact
        // reset-state parity: the Pause phase's sole entry re-seeds the
        // counter to 1 anyway)
        self.paused = false;
        self.pause_anim = 0;

        // C: Miner_SetSeq(0, 20)
        self.miner_fx.set_seq(0, 20);

        // gameLives = 7
        self.lives = 7;

        // audio_music(MUS_GAME, gameMusic)
        let music = self.music;
        self.send_audio(AudioCommand::Music(MusicScore::Game, music));
    }

    pub(crate) fn game_cheat_enabled(&mut self) {
        if self.paused {
            // gameFrame = 1
            self.frame = true;

            // Pause with cheat: no ticker, no drawer.
            self.dispatch
                .set_screen(Screen::Game(GamePhase::PauseCheat));

            // game_draw_status(); self.video.set_border(levelBorder[gameLevel])
            self.game_draw_status();
            self.video.set_border(
                u8::try_from(LEVEL_BORDER[self.level.index()]).expect("border palette index"),
            );
        }

        // cheatEnabled = 1
        self.cheat_enabled = true;

        // C: Robots_DrawCheat()
        RobotsState::draw_cheat(&mut self.video);
    }

    pub(crate) fn game_change_level(&mut self, dir: Direction) {
        // int level = level_dir(dir) - the raw map cell (i32; 0 is the "no exit"
        // sentinel, which collides with valid room 0 - see LevelData.map).
        let target = room_from_map_cell(level_dir(self.level, dir));

        // Special case for R_ABOVE from THEDRIVE or FIRSTLANDING
        if dir == Direction::Above
            && ((target == THEDRIVE && self.miner.x > 22 && self.miner.x < 32)
                || (target == FIRSTLANDING && self.miner.x > 182))
        {
            // minerWilly.air = 2; return
            self.miner.air = 2;
            return;
        }

        // gameLevel = level
        self.level = target;

        // Update minerWilly based on direction
        match dir {
            Direction::Above => {
                // minerWilly.y = 13 * 8 = 104
                self.miner.y = 13 * 8;
                // minerWilly.x = (minerWilly.tile & 31) * 8
                self.miner.x = (self.miner.tile & 31) * 8;
                // minerWilly.tile = 13 * 32 + (minerWilly.tile & 31)
                self.miner.tile = 13 * 32 + (self.miner.tile & 31);
                // minerWilly.align = 4
                self.miner.align = 4;
                // minerWilly.air = 0
                self.miner.air = 0;
            }
            Direction::Right => {
                // minerWilly.x = 0
                self.miner.x = 0;
                // minerWilly.tile &= ~31
                self.miner.tile &= !31;
            }
            Direction::Below => {
                // if (minerWilly.air < 11) { minerWilly.air = 2; }
                if self.miner.air < 11 {
                    self.miner.air = 2;
                }
                // minerWilly.y = 0
                self.miner.y = 0;
                // minerWilly.tile &= 31
                self.miner.tile &= 31;
            }
            Direction::Left => {
                // minerWilly.x = 30 * 8 = 240
                self.miner.x = 30 * 8;
                // minerWilly.tile |= 30
                self.miner.tile |= 30;
            }
        }

        self.game_init_room();
    }

    pub(crate) fn do_draw_once(&mut self) {
        self.do_game_drawer();

        // The old DRAWER-slot clear after the one-shot draw.
        self.dispatch
            .set_screen(Screen::Game(GamePhase::PauseCheat));
    }

    pub(crate) fn do_game_ticker(&mut self) {
        // Inactivity check: pause after 5 minutes when music stopped
        if !self.music {
            let old = self.inactivity_timer;
            self.inactivity_timer += 1;
            if old == 256 * 5 && self.mode < GameMode::Running {
                self.game_pause(true);
                return;
            }
        }

        // Miner animation
        if self.music {
            self.miner_fx.inc_seq();
        }

        // Update game frame
        let frame = timer_update(&mut self.timer);
        self.frame = frame != 0;
        if frame == 0 {
            return;
        }

        // Tick level and robots.
        self.levels.ticker();
        self.robots
            .ticker(&self.miner, self.clock_ticks, &mut self.audio_cmds);

        // GM_TOILET mode: return to title after timeout
        if self.mode == GameMode::Toilet {
            let old_ticks = self.clock_ticks;
            self.clock_ticks += 1;
            if old_ticks == 256 {
                self.dispatch
                    .queue_pending(Pending::Enter(Screen::Title(TitlePhase::Init)));
            }
            return;
        }

        // Tick miner
        self.miner_ticker();

        // GM_RUNNING mode
        if self.mode == GameMode::Running {
            self.miner.frame |= 1;

            if self.miner.x == 224 && self.level == THEBATHROOM {
                self.mode = GameMode::Toilet;
                self.robots.flush();
                self.clock_ticks = 0;
            }
            return;
        }

        // GM_MARIA mode: check for victory
        if self.mode == GameMode::Maria
            && self.level == MASTERBEDROOM
            && self.miner.air == 0
            && self.miner.x == 40
        {
            self.mode = GameMode::Running;
        }

        // Tick rope
        self.rope.tick();

        // Tick clock
        self.clock_ticker();
    }

    pub(crate) fn game_got_item(&mut self, pan_x: i32) {
        // gameScoreItems++
        self.score_items += 1;

        // game_draw_status()
        self.game_draw_status();

        // if (--itemCount == 0) { gameMode = GM_MARIA; }
        // (atomic fetch_sub returned the pre-decrement value; `--itemCount == 0`
        // compares after decrementing, exactly like this)
        self.item_count -= 1;
        if self.item_count == 0 {
            self.mode = GameMode::Maria;
        }

        // C: audioPanX = minerWilly.x; Audio_Sfx(SFX_ITEM). pan_x is passed in
        // because the caller reads self.miner.x (borrow-wise the field is
        // borrowed for the call).
        self.send_audio(AudioCommand::Sfx(Sfx::Item, pan_x));
    }

    // Port of C's ClockTicker; called once per game frame from do_game_ticker.
    pub(crate) fn clock_ticker(&mut self) {
        // [ed: porting comments over directly]
        // 256 frames = 1 game minute
        // 19 game hours = 6.75... actual hours (19 * 60 * 256 / 12 / 60 / 60)
        // there's a guy on YouTube that can do it in less than 20m
        //  (2m15s using cheat mode)
        // Plain RMW: read the old value first (the atomic fetch_add returned
        // the pre-increment value), so `< 256` matches C's
        // `gameClockTicks++ < 256` exactly (a tick fires on the 257th call).
        let old = self.clock_ticks;
        self.clock_ticks += 1;
        if old < 256 {
            return;
        }

        self.clock_ticks = 0;

        let flipped_to_am = self.score_clock.tick_minute();
        if flipped_to_am && self.mode < GameMode::Maria {
            self.dispatch
                .queue_pending(Pending::Enter(Screen::GameOver(GameOverPhase::Init)));
        }

        self.clock_redraw = true;
    }

    pub(crate) fn game_draw_lives(&mut self) {
        let lives = usize::try_from(self.lives).expect("lives >= 0 at draw");

        // Upstream a53b948: lives animate with musicClock >> 4, as in the original.
        let music_frame = self.audio_music_clock() >> 4;
        for (l, &ink) in LIFE_INK.iter().enumerate().take(lives) {
            let pos = LIVES + l * LIFE_SPRITE_WIDTH;
            miner_draw_sprite(
                &mut self.video,
                i32::try_from(pos).expect("lives row position fits i32"),
                0x0,
                ink,
                music_frame,
            );
        }
    }

    pub(crate) fn game_draw_status(&mut self) {
        // self.video.pixel_paper_fill(128 * WIDTH, 64 * WIDTH, 0x0);
        self.video.pixel_paper_fill(128 * WIDTH, 64 * WIDTH, 0x0);

        // self.video.pixel_ink_fill(129 * WIDTH, 8 * WIDTH, 0x6);
        self.video.pixel_ink_fill(129 * WIDTH, 8 * WIDTH, 0x6);

        // self.video.write_large(4, STATUS, "\x1\x0\x2\x1" "I" "\x2\x2" "t" "\x2\x3" "e" "\x2\x4" "m" "\x2\x5" "s");
        // Using vec! for the byte string as requested
        let items_label: Vec<u8> = vec![
            0x1, 0x0, 0x2, 0x1, b'I', 0x2, 0x2, b't', 0x2, 0x3, b'e', 0x2, 0x4, b'm', 0x2, 0x5,
            b's', 0,
        ];
        self.video.write_large(
            4,
            i32::try_from(STATUS).expect("STATUS fits i32"),
            &items_label[..],
        );

        // DrawItems() equivalent: the two digit slots of the items count sit at
        // fixed offsets (tens [4], ones [7]) after the leading control pairs.
        const ITEMS_TENS_SLOT: usize = 4;
        const ITEMS_ONES_SLOT: usize = 7;

        let score_items = self.score_items;
        let mut items_text: Vec<u8> = vec![0x1, 0x0, 0x2, 0x6, b' ', 0x2, 0x7, b' ', 0];

        items_text[ITEMS_ONES_SLOT] = (score_items % 10) + b'0';
        if score_items > 9 {
            items_text[ITEMS_TENS_SLOT] = (score_items / 10) + b'0';
        }

        self.video.write_large(
            6 * 8 + 4,
            i32::try_from(STATUS).expect("STATUS fits i32"),
            &items_text[..],
        );

        // do_draw_clock();
        self.do_draw_clock();

        // C: GameDrawLives();
        self.game_draw_lives();
    }
}

impl Game {
    // Run one game tick: the pending one-shot (dispatch step 1), then each
    // of this frame's input events through the current screen's responder
    // (step 2), then the screen's ticker (step 4) and drawer (step 5).
    // `input` is the platform's snapshot for this frame; it is stored on
    // self so responders/tickers can also poll held keys and joystick
    // mid-frame. Shared by live play and replay so both run the exact same
    // frame logic. The four reads happen at exactly these points, in this
    // order — a screen write from an earlier phase is visible later in the
    // same frame, and a queued pending only on the next frame (see
    // dispatch.rs). The dispatch run_* stay free fns (METHODS.md Rule C),
    // so they are called with self here.
    pub(crate) fn frame(&mut self, timer_flash: &mut Timer, input: FrameInput) {
        self.input = input;
        crate::dispatch::run_pending(self);
        self.drain_audio();
        while let Some(input) = self.input.next_event() {
            if input != Key::None {
                crate::dispatch::run_responder(self, input);
            }
        }
        self.drain_audio();
        crate::dispatch::run_ticker(self);
        self.drain_audio();
        crate::dispatch::run_drawer(self);
        self.drain_audio();
        // timer_flash keeps rate == 0 (25 / (TICKRATE * 8) = 25/480), so
        // timer_update returns only 0 or 1 and `!= 0` is the exact bool flip.
        self.flash ^= timer_update(timer_flash) != 0;
    }
}

/// Re-wrap a `LevelData.map` exit cell as a `RoomId`. The cells are
/// data-guaranteed rooms (0..=59); 0 doubles as the "no exit" sentinel,
/// which collides with valid room 0 - documented on `LevelData.map`.
/// `from_index` re-asserts the bound, which never fires on the data.
fn room_from_map_cell(cell: i32) -> RoomId {
    RoomId::from_index(u8::try_from(cell).expect("map cell fits u8"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facing_sprite_row_pins_the_c_packing() {
        // C: (dir << 2) | frame with D_RIGHT=0, D_LEFT=1, frame 0..=3.
        for frame in 0..4 {
            assert_eq!(Facing::Right.sprite_row(frame), frame);
            assert_eq!(Facing::Left.sprite_row(frame), 4 + frame);
        }
        assert_eq!(Facing::default(), Facing::Right);
    }

    // The C original compares the mode as an int (`gameMode < GM_RUNNING`):
    // the derived PartialOrd must keep state.h's declaration order.
    #[test]
    fn game_mode_ordering_matches_the_c_enum() {
        assert!(GameMode::Normal < GameMode::Maria);
        assert!(GameMode::Maria < GameMode::Running);
        assert!(GameMode::Running < GameMode::Toilet);
    }

    #[test]
    fn change_level_above_guard() {
        // level and the miner both live on the owned Game now (Phases 4a/5).
        let mut world = Game::new(0, "test", -1);
        let above = Direction::Above;

        // Set current room + Willy's x (tile kept consistent).
        let setup = |world: &mut Game, level: RoomId, x: i32| {
            world.level = level;
            world.miner.x = x;
            world.miner.y = 104;
            world.miner.tile = 13 * 32 + (x / 8);
            world.miner.air = 0;
        };
        let change = |world: &mut Game, dir: Direction| {
            world.game_change_level(dir);
        };

        // Guarded: entering The Drive from below with 22 < x < 32 is blocked.
        setup(&mut world, RoomId::from_index(45), 25);
        change(&mut world, above);
        assert_eq!(world.level, RoomId::from_index(45));
        assert_eq!(world.miner.air, 2);

        // Guarded: entering First Landing from below with x > 182 is blocked.
        setup(&mut world, RoomId::from_index(22), 200);
        change(&mut world, above);
        assert_eq!(world.level, RoomId::from_index(22));
        assert_eq!(world.miner.air, 2);

        // Boundaries are strict: x == 22 and x == 182 are NOT blocked.
        setup(&mut world, RoomId::from_index(45), 22);
        change(&mut world, above);
        assert_eq!(world.level, THEDRIVE); // 4
        assert_eq!(world.miner.y, 104); // Above branch repositions

        setup(&mut world, RoomId::from_index(22), 182);
        change(&mut world, above);
        assert_eq!(world.level, FIRSTLANDING); // 28

        // Unguarded plain Above transition: First Landing (28) -> Top Landing (34).
        setup(&mut world, RoomId::from_index(28), 40);
        change(&mut world, above);
        assert_eq!(world.level, RoomId::from_index(34));
    }
}
