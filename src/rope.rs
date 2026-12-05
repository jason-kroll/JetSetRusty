// Port of rope.c — the rope swing physics and rendering.
use crate::common::{RoomId, WIDTH};
use crate::game::{
    COLDSTORE, Direction, Facing, Miner, ONTHEROOF, QUIRKAFLEEG, SWIMMINGPOOL, THEBEACH,
};
use crate::levels::level_dir;
use crate::video::Video;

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
// Rope state - main-thread-only, plain fields held by Game (Phase 7c)
// ----------------------------------------------------------------------------

pub(crate) struct RopeState {
    dir: SwingDir,
    pos: i32,
    hold: bool,
    x: i32,
    /// Which way the hanging segments offset: C's 0/1 `ropeSide` bit
    /// (false = old 0). Flips each time the swing crosses pos == 0.
    side: bool,
    ink: u8,
    /// Whether the current room has a rope, set by `RopeState::init` per
    /// room. The old ROPE_TICKER/ROPE_DRAWER fn-pointer slots collapse into
    /// this one flag: when set, `RopeState::tick`/`draw` run the rope
    /// handlers; when clear they do nothing.
    active: bool,
}

impl RopeState {
    pub(crate) const fn new() -> Self {
        Self {
            dir: SwingDir::Left,
            pos: 0,
            hold: false,
            x: 0,
            side: false,
            ink: 0,
            active: false,
        }
    }
}

impl RopeState {
    /// Tick the rope if the current room has one (called from the game
    /// ticker).
    // C: Rope_Ticker
    pub(crate) fn tick(&mut self) {
        if !self.active {
            return;
        }
        let dir = self.dir;
        let side = self.side;
        let step = dir.step_sign(side) * 2;

        let new_pos = self.pos + step;
        self.pos = new_pos;

        if new_pos < 16 {
            self.pos = new_pos + step;
        } else if new_pos == 54 {
            self.dir = dir.opposite();
        }
    }

    /// Draw the rope if the current room has one (called from the game
    /// drawer, which owns the Game).
    // C: Rope_Drawer
    pub(crate) fn draw(
        &mut self,
        miner: &mut Miner,
        willy_rope: &mut i32,
        video: &mut Video,
        level: RoomId,
    ) {
        if !self.active {
            return;
        }
        let data_idx = usize::try_from(self.pos).expect("rope pos >= 0");
        let ink = self.ink;

        let mut x = self.x * 8;
        let mut y: i32 = 0;

        video.draw_rope_seg(x, ink);

        if self.pos == 0 {
            self.side = !self.side;
        }

        for (seg, data) in (1..ROPE_SEGS).zip(ROPE_DATA.iter().skip(data_idx)) {
            y += data.y;
            // C: ROPE_MOVE[side] - segments offset against side's bit
            // (false = old 0 = -1, true = old 1 = +1).
            x -= data.x * if self.side { 1 } else { -1 };

            let pos = y * WIDTH + x;

            // Check for Willy collision
            let willy_rope_zero = *willy_rope == 0;
            if willy_rope_zero && video.has_willy_at(pos) {
                *willy_rope = seg;
                self.hold = true;
            }

            // Handle Willy position if holding rope
            let willy_on_rope = *willy_rope == seg;
            if willy_on_rope && self.hold {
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

            video.draw_rope_seg_inner(pos, ink);
        }

        // Handle negative minerWillyRope
        if *willy_rope < 0 {
            *willy_rope += 1;
            self.hold = false;
            return;
        }

        // Handle rope movement when holding
        if self.hold {
            let willy_moving = miner.moving;
            if willy_moving {
                let dir = self.dir;
                // C: ROPE_MOVE[dir ^ willy_dir] with willy_dir = D_LEFT as 0/1.
                let willy_left = miner.dir == Facing::Left;
                let current_rope = *willy_rope;
                let seg = current_rope + dir.step_sign(willy_left);

                let adjusted_seg = if level_dir(level, Direction::Above).is_none() && seg < 15 {
                    15
                } else {
                    seg
                };

                if adjusted_seg < ROPE_SEGS {
                    *willy_rope = adjusted_seg;
                    return;
                }

                *willy_rope = -16;
                miner.y &= 124;
                miner.air = 0;
            }
        }
    }
}

// C: Rope_Init
impl RopeState {
    pub(crate) fn init(&mut self, level: RoomId) {
        let (x, ink) = match level {
            QUIRKAFLEEG => (16, 6),
            ONTHEROOF => (16, 4),
            COLDSTORE => (16, 6),
            SWIMMINGPOOL => (16, 7),
            THEBEACH => (14, 5),
            _ => {
                self.active = false;
                return;
            }
        };

        self.x = x;
        self.ink = ink;
        self.dir = SwingDir::Left; // C: ropeDir = 0
        self.pos = 34;
        self.side = false;
        self.hold = false;
        self.active = true;
    }
}
