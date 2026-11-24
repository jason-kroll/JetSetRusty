// Port of rope.c — the rope swing physics and rendering.
use crate::common::WIDTH;
use crate::game::{
    COLDSTORE, Direction, Facing, GAME_STATE, Miner, ONTHEROOF, QUIRKAFLEEG, SWIMMINGPOOL, THEBEACH,
};
use crate::levels::level_dir;
use crate::video::{
    VIDEO_PIXEL, buf_index, video_draw_rope_seg, video_draw_rope_seg_inner, video_pixel_has_willy,
};
use std::cell::{Cell, RefCell};
use std::sync::atomic::Ordering;

const ROPE_SEGS: i32 = 33;

// ----------------------------------------------------------------------------
// Rope animation data (immutable, no unsafe needed)
// ----------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct RopeData {
    x: i32,
    y: i32,
}

impl RopeData {
    const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

static ROPE_DATA: [RopeData; 86] = [
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(0, 3),
    RopeData::new(1, 3),
    RopeData::new(1, 3),
    RopeData::new(1, 3),
    RopeData::new(1, 3),
    RopeData::new(1, 3),
    RopeData::new(1, 3),
    RopeData::new(1, 3),
    RopeData::new(1, 3),
    RopeData::new(1, 3),
    RopeData::new(1, 3),
    RopeData::new(1, 3),
    RopeData::new(1, 3),
    RopeData::new(2, 3),
    RopeData::new(2, 3),
    RopeData::new(2, 3),
    RopeData::new(2, 3),
    RopeData::new(2, 2),
    RopeData::new(2, 3),
    RopeData::new(2, 3),
    RopeData::new(2, 2),
    RopeData::new(2, 3),
    RopeData::new(2, 2),
    RopeData::new(2, 3),
    RopeData::new(2, 2),
    RopeData::new(2, 3),
    RopeData::new(2, 2),
    RopeData::new(2, 2),
    RopeData::new(2, 2),
    RopeData::new(2, 3),
    RopeData::new(2, 2),
    RopeData::new(2, 2),
    RopeData::new(2, 2),
    RopeData::new(2, 2),
    RopeData::new(2, 2),
    RopeData::new(1, 2),
    RopeData::new(2, 2),
    RopeData::new(2, 2),
    RopeData::new(1, 2),
    RopeData::new(1, 2),
    RopeData::new(2, 2),
    RopeData::new(1, 2),
    RopeData::new(1, 2),
    RopeData::new(2, 2),
    RopeData::new(2, 2),
    RopeData::new(3, 2),
    RopeData::new(2, 2),
    RopeData::new(3, 2),
    RopeData::new(2, 2),
    RopeData::new(3, 2),
    RopeData::new(3, 2),
    RopeData::new(3, 2),
    RopeData::new(3, 2),
    RopeData::new(3, 2),
    RopeData::new(3, 2),
];

/// The rope's swing direction, C's 0/1 `ropeDir` bit (Left = old 0, Right
/// = old 1). C only ever combined it by xor (`ROPE_MOVE[dir ^ side]`,
/// `dir ^ 1` at the swing's end), so the variant names are nominal — the
/// C bit values are what matter and they are pinned by the goldens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SwingDir {
    Left,
    Right,
}

impl SwingDir {
    fn opposite(self) -> Self {
        match self {
            SwingDir::Left => SwingDir::Right,
            SwingDir::Right => SwingDir::Left,
        }
    }

    /// C's `ROPE_MOVE[dir ^ bit]` lookup, typed. The deleted table was
    /// `[-1, 1]`, so the result is -1 when `bit` encodes the same C bit as
    /// this direction and +1 otherwise.
    fn step_sign(self, bit: bool) -> i32 {
        if (self == SwingDir::Right) == bit {
            -1
        } else {
            1
        }
    }
}

// ----------------------------------------------------------------------------
// Rope state — main-thread-only, plain fields behind a thread-local RefCell
// ----------------------------------------------------------------------------

struct RopeState {
    dir: SwingDir,
    pos: i32,
    hold: bool,
    x: i32,
    /// Which way the hanging segments offset: C's 0/1 `ropeSide` bit
    /// (false = old 0). Flips each time the swing crosses pos == 0.
    side: bool,
    ink: u8,
}

thread_local! {
    // Nothing outside the main thread reads the rope state (the audio
    // thread uses AUDIO_STATE exclusively — AGENTS.md Audio Model), so
    // plain fields behind a thread-local RefCell, the same pattern as
    // robots.rs's ROBOT_THIS.
    static ROPE: RefCell<RopeState> = const {
        RefCell::new(RopeState {
            dir: SwingDir::Left,
            pos: 0,
            hold: false,
            x: 0,
            side: false,
            ink: 0,
        })
    };
}

// Whether the current room has a rope, set by rope_init per room. The old
// ROPE_TICKER/ROPE_DRAWER fn-pointer slots collapse into this one flag:
// when set, rope_tick/rope_draw run the rope handlers; when clear they do
// nothing.
thread_local! {
    static ROPE_ACTIVE: Cell<bool> = const { Cell::new(false) };
}

/// Tick the rope if the current room has one (called from the game ticker).
pub(crate) fn rope_tick() {
    if ROPE_ACTIVE.with(Cell::get) {
        do_rope_ticker();
    }
}

/// Draw the rope if the current room has one (called from the game drawer,
/// which holds the one miner lock).
pub(crate) fn rope_draw(miner: &mut Miner) {
    if ROPE_ACTIVE.with(Cell::get) {
        do_rope_drawer(miner);
    }
}

// ----------------------------------------------------------------------------
// Internal implementation
// ----------------------------------------------------------------------------

fn do_rope_drawer(miner: &mut Miner) {
    ROPE.with(|state| {
        let mut rope = state.borrow_mut();
        let data_idx = usize::try_from(rope.pos).expect("rope pos >= 0");
        let ink = rope.ink;

        let mut x = rope.x * 8;
        let mut y: i32 = 0;

        video_draw_rope_seg(x, ink);

        if rope.pos == 0 {
            rope.side = !rope.side;
        }

        let mut pixels = VIDEO_PIXEL.lock().expect("VIDEO_PIXEL lock poisoned");
        for (seg, data) in (1..ROPE_SEGS).zip(ROPE_DATA.iter().skip(data_idx)) {
            y += data.y;
            // C: ROPE_MOVE[side] — segments offset against side's bit
            // (false = old 0 = -1, true = old 1 = +1).
            x -= data.x * if rope.side { 1 } else { -1 };

            let pos = y * WIDTH + x;

            // Check for Willy collision
            let willy_rope_zero = GAME_STATE.miner_willy_rope.load(Ordering::Relaxed) == 0;
            if willy_rope_zero && video_pixel_has_willy(&pixels[buf_index(pos)]) {
                GAME_STATE.miner_willy_rope.store(seg, Ordering::Relaxed);
                rope.hold = true;
            }

            // Handle Willy position if holding rope
            let willy_on_rope = GAME_STATE.miner_willy_rope.load(Ordering::Relaxed) == seg;
            if willy_on_rope && rope.hold {
                let willy_x = x & 248;
                let willy_y = y - 8;

                let frame = if (x & 6) == 6 {
                    1
                } else if (x & 4) != 0 {
                    0
                } else {
                    if (x & 2) != 0 { 3 } else { 2 }
                };

                miner.x = if frame < 2 { willy_x } else { willy_x - 8 };
                miner.y = willy_y;
                miner.frame = frame;
                miner.tile = miner.y / 8 * 32 + miner.x / 8;
                miner.align = 4;
            }

            video_draw_rope_seg_inner(&mut pixels, pos, ink);
        }

        // Handle negative minerWillyRope
        if GAME_STATE.miner_willy_rope.load(Ordering::Relaxed) < 0 {
            GAME_STATE.miner_willy_rope.fetch_add(1, Ordering::Relaxed);
            rope.hold = false;
            return;
        }

        // Handle rope movement when holding
        if rope.hold {
            let willy_moving = miner.moving;
            if willy_moving {
                let dir = rope.dir;
                // C: ROPE_MOVE[dir ^ willy_dir] with willy_dir = D_LEFT as 0/1.
                let willy_left = miner.dir == Facing::Left;
                let current_rope = GAME_STATE.miner_willy_rope.load(Ordering::Relaxed);
                let seg = current_rope + dir.step_sign(willy_left);

                let level_dir = level_dir(Direction::Above);
                let adjusted_seg = if level_dir == 0 && seg < 15 { 15 } else { seg };

                if adjusted_seg < ROPE_SEGS {
                    GAME_STATE
                        .miner_willy_rope
                        .store(adjusted_seg, Ordering::Relaxed);
                    return;
                }

                GAME_STATE.miner_willy_rope.store(-16, Ordering::Relaxed);
                miner.y &= 124;
                miner.air = 0;
            }
        }
    });
}

fn do_rope_ticker() {
    ROPE.with(|state| {
        let mut rope = state.borrow_mut();
        let dir = rope.dir;
        let side = rope.side;
        let step = dir.step_sign(side) * 2;

        let new_pos = rope.pos + step;
        rope.pos = new_pos;

        if new_pos < 16 {
            rope.pos = new_pos + step;
        } else if new_pos == 54 {
            rope.dir = dir.opposite();
        }
    });
}

pub(crate) fn rope_init() {
    let level = GAME_STATE.level.load(Ordering::Relaxed);
    let (x, ink) = match level {
        QUIRKAFLEEG => (16, 6),
        ONTHEROOF => (16, 4),
        COLDSTORE => (16, 6),
        SWIMMINGPOOL => (16, 7),
        THEBEACH => (14, 5),
        _ => {
            ROPE_ACTIVE.with(|c| c.set(false));
            return;
        }
    };

    ROPE.with(|state| {
        let mut rope = state.borrow_mut();
        rope.x = x;
        rope.ink = ink;
        rope.dir = SwingDir::Left; // C: ropeDir = 0
        rope.pos = 34;
        rope.side = false;
        rope.hold = false;
    });

    ROPE_ACTIVE.with(|c| c.set(true));
}
