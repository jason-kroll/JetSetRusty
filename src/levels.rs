use crate::common::{RoomId, WIDTH};
use crate::game::Direction;
use crate::video::{Video, video_text_width};

const LEVEL_W: usize = 32;
const LEVEL_HEIGHT: usize = 16;
const LEVEL_TILES: usize = LEVEL_W * LEVEL_HEIGHT; // 32 * 16 is 512

// PartialOrd derives the C declaration order — what the physics meant by
// `tile > T_SPACE as int`: Item < Space < everything floor-like < Harm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd)]
pub(crate) enum TileType {
    Item,
    Space,
    Solid,
    Floor,
    SolidFloor,
    ConveyL,
    ConveyR,
    RampL,
    RampR,
    RampLC,
    RampRC,
    Harm,
}

#[derive(Clone, Copy)]
struct LevelInfo {
    pub(crate) attr: u16,
    pub(crate) tile_type: TileType,
}

#[derive(Clone, Copy)]
struct LevelData {
    pub(crate) title: &'static str,
    // Exit cells: the target room 1..=59, or 0 = "no exit" (inherited from
    // C, where 0 collides with valid room 0). Kept i32 for that sentinel;
    // see room_from_map_cell in game.rs.
    pub(crate) map: [i32; 4],
    pub(crate) data: [i32; LEVEL_TILES],
    pub(crate) gfx: [[u8; 8]; 10],
    pub(crate) info: [LevelInfo; 10],
    pub(crate) item_count: usize,
    pub(crate) item: [i32; 12],
}

// ---- level! DSL -----------------------------------------------------------------------
//
// LEVEL_DATA is transcribed from the C original's room tables, and the grid
// half of it is the part nobody can review: the layout is 16x32 cells, but
// `data: [i32; 512]` is a flat run that rustfmt rewraps at will, so no row is
// visible in the source. The level! macro expands to exactly the same struct
// but writes the room the way it is drawn:
//
//   - grid: one glyph per cell; '.' is tile 0, '1'-'9' the room's tile slots.
//     A row that is not 32 cells, or a bad glyph, panics in the const parser —
//     inside a static's constant evaluation that is a compile error.
//   - tiles: the ten tile slots in order, pairing each slot's sprite with the
//     attr/type that the flattened arrays kept apart (gfx[] and info[]). The
//     index prefix is a review aid; the position in the list is what counts.
//     `gfx *` is GFX_SPACE.
//   - exits: map[] in Direction order (NESW or Above, Right, Below, Left), each
//     i32 is a room index.
//     NOTE: 0 is used for "no exit" but this is only enforced by room design!
//           0 actually means The Off License, so if you were to tinker with the
//           room layouts you could potentially have Willy walking into the Off
//           License (presumably by accident) all over the place. There is
//           nothing to check map consistency, I mean this was a tiny game for
//           a 48K Z80 machine.
//
//   . Sp and the C original both read 0
//     as "no exit" — the movement code only changes roomks on a nonzero cell
//     — so `none` is exact.
//   - items: the bare positions; the zero padding C wrote into item[] and the
//     count it stored in itemCount are both derived.

/// The const grid parser behind level!. '.' is tile 0, '1'-'9' are tiles 1-9;
/// any other glyph, or a row that is not LEVEL_W cells wide, panics — in the
/// static's constant evaluation, a compile error.
const fn parse_grid(rows: [&'static str; LEVEL_HEIGHT]) -> [i32; LEVEL_TILES] {
    let mut data = [0i32; LEVEL_TILES];
    let mut r = 0;
    while r < LEVEL_HEIGHT {
        let row = rows[r].as_bytes();
        if row.len() != LEVEL_W {
            panic!("level! grid row is not 32 cells wide");
        }
        let mut c = 0;
        while c < LEVEL_W {
            data[r * LEVEL_W + c] = match row[c] {
                b'.' => 0,
                b'1'..=b'9' => (row[c] - b'0') as i32,
                _ => panic!("level! grid glyph is not '.' or a digit 1-9"),
            };
            c += 1;
        }
        r += 1;
    }
    data
}

/// The [i32; 12] item list, zero-padded the way the flattened literal was.
const fn item_positions(list: &[i32]) -> [i32; 12] {
    if list.len() > 12 {
        panic!("level! lists more than 12 item positions");
    }
    let mut item = [0i32; 12];
    let mut i = 0;
    while i < list.len() {
        item[i] = list[i];
        i += 1;
    }
    item
}

/// The count the flattened literal stored beside the padded list.
const fn item_count_of(list: &[i32]) -> usize {
    list.len()
}

/// `gfx *` — the blank sprite every unfilled slot shares.
macro_rules! tile_gfx {
    (*) => {
        GFX_SPACE
    };
    ([$($glyph:literal),*]) => {
        [$($glyph),*]
    };
}

/// `exits x: none` — the flattened literal's zero, which no room transition
/// ever reads as room 0.
macro_rules! exit {
    (none) => {
        0
    };
    ($room:literal) => {
        $room
    };
}

macro_rules! level {
    (
        title: $title:literal,
        exits {
            above: $above:tt, right: $right:tt,
            below: $below:tt, left: $left:tt $(,)?
        },
        tiles {
            $($idx:literal : $kind:ident attr $attr:literal gfx $sprite:tt;)*
        },
        grid {
            $($row:literal),* $(,)?
        },
        items [$($item:literal),* $(,)?],
    ) => {
        LevelData {
            title: $title,
            map: [exit!($above), exit!($right), exit!($below), exit!($left)],
            data: parse_grid([$($row),*]),
            gfx: [$(tile_gfx!($sprite)),*],
            info: [$(LevelInfo { attr: $attr, tile_type: TileType::$kind }),*],
            item_count: item_count_of(&[$($item),*]),
            item: item_positions(&[$($item),*]),
        }
    };
}

static LEVEL_DATA: [LevelData; 60] = [
    // Level 0: The Off Licence
    LevelData {
        title: "The Off Licence",
        map: [0, 0, 0, 1],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 3, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
            3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 5, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 5, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
        ],
        gfx: [
            GFX_SPACE,
            [24, 24, 60, 126, 98, 98, 98, 126],
            [51, 255, 51, 0, 255, 0, 170, 0],
            [34, 255, 136, 255, 34, 255, 136, 255],
            [255, 222, 108, 136, 18, 64, 4, 0],
            [3, 0, 12, 0, 48, 0, 192, 0],
            [248, 136, 158, 189, 189, 158, 136, 248],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x06,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x26,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x01,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 12,
        item: [147, 148, 149, 150, 151, 152, 153, 154, 155, 156, 157, 158],
    },
    // Level 1: The Bridge
    LevelData {
        title: "The Bridge",
        map: [0, 0, 0, 2],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 3, 0, 0, 0, 0, 0, 3, 3, 3, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 3, 3, 0, 0, 0, 0, 0, 3, 3,
            3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 3, 3, 3, 6, 6, 6, 6,
            6, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 4, 4, 4, 4, 4, 3, 3, 3, 3, 2,
            2, 2, 2, 2, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            [1, 64, 4, 70, 79, 121, 240, 249],
            [34, 119, 34, 136, 34, 119, 34, 136],
            [255, 255, 253, 187, 214, 114, 96, 64],
            [3, 3, 12, 12, 50, 55, 194, 200],
            [3, 132, 72, 48, 3, 132, 72, 48],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x54,
                tile_type: TileType::ConveyR,
            },
            LevelInfo {
                attr: 0x06,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x06,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x57,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 2: Under the MegaTree
    LevelData {
        title: "Under the MegaTree",
        map: [0, 1, 0, 3],
        data: [
            0, 0, 0, 0, 0, 0, 0, 5, 5, 5, 5, 5, 5, 0, 5, 5, 5, 5, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 5, 5, 5, 5, 5, 0, 5, 5, 5, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 5, 5, 5, 4, 0, 0, 4, 4, 5, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 0, 0, 0, 0, 0,
            4, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            4, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 4, 4, 0, 0, 4, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
        ],
        gfx: [
            GFX_SPACE,
            [129, 66, 36, 24, 60, 24, 60, 195],
            GFX_SPACE,
            [189, 170, 93, 162, 243, 10, 6, 1],
            [215, 179, 117, 109, 92, 24, 8, 4],
            [73, 106, 59, 58, 252, 30, 107, 232],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x06,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 1,
        item: [22, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 3: At the Foot of the MegaTree
    LevelData {
        title: "At the Foot of the MegaTree",
        map: [8, 2, 0, 4],
        data: [
            0, 6, 0, 0, 6, 0, 0, 6, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 6, 0, 0, 6, 0, 0, 6, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 0, 6, 0, 0, 6, 0, 0, 6, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 6, 0, 0, 6, 0, 0, 3, 0, 0, 0, 0, 4, 4, 4, 3, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 6, 0, 0, 6, 0, 0, 3, 4, 0, 0, 0, 0, 0,
            0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 6, 0, 0, 6, 0, 0, 6, 0, 0, 3, 0, 0, 4,
            4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 6, 0, 0, 6, 0, 0, 3,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 6, 0, 0, 6,
            0, 0, 3, 4, 0, 0, 0, 0, 0, 4, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 6, 0, 0, 6,
            0, 0, 6, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6,
            0, 0, 6, 0, 0, 6, 0, 0, 3, 0, 0, 0, 0, 0, 4, 4, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 6, 0, 0, 0, 0, 0, 6, 0, 0, 3, 4, 4, 5, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 5, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 5, 0, 0, 3, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
        ],
        gfx: [
            GFX_SPACE,
            [64, 160, 92, 34, 33, 34, 20, 8],
            GFX_SPACE,
            [171, 171, 173, 170, 170, 174, 85, 85],
            [240, 249, 191, 31, 12, 16, 40, 68],
            [192, 0, 48, 0, 12, 0, 3, 0],
            [110, 116, 56, 30, 110, 116, 56, 30],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x26,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampL,
            },
            LevelInfo {
                attr: 0x06,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 3,
        item: [324, 353, 359, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 4: The Drive
    LevelData {
        title: "The Drive",
        map: [6, 3, 45, 5],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 5, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3,
            3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 2, 0, 0, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 3, 3, 3, 3, 3, 3, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 4, 4, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            [123, 0, 237, 0, 170, 85, 170, 85],
            [112, 7, 119, 119, 0, 59, 11, 125],
            [170, 85, 170, 255, 255, 85, 170, 85],
            [192, 64, 112, 112, 12, 116, 119, 5],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x02,
                tile_type: TileType::ConveyR,
            },
            LevelInfo {
                attr: 0x15,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x06,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x05,
                tile_type: TileType::RampL,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 5: The Security Guard
    LevelData {
        title: "The Security Guard",
        map: [10, 4, 6, 19],
        data: [
            3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 0, 0, 0, 0, 5, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 0, 0, 0, 0, 0,
            5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 0, 0,
            4, 4, 4, 4, 4, 4, 0, 0, 4, 0, 0, 4, 0, 0, 4, 4, 4, 4, 0, 0, 4, 4, 4, 4, 4, 4, 4, 3, 3,
            3, 0, 0, 3, 3, 3, 3, 3, 3, 0, 0, 3, 0, 0, 3, 0, 0, 3, 3, 3, 3, 0, 0, 3, 3, 3, 3, 3, 3,
            3, 3, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 0, 0, 3, 0, 0, 3, 0, 0, 3, 3, 3, 3, 0, 0, 3, 3, 3,
            3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 0, 0, 3, 0, 0, 3, 0, 0, 3, 3, 3, 3, 0, 0,
            3, 3, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 0, 0, 3, 0, 0, 3, 0, 0, 3, 3, 3,
            3, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            [111, 0, 183, 0, 170, 85, 170, 85],
            [14, 198, 149, 176, 54, 134, 192, 237],
            [255, 255, 170, 85, 170, 85, 170, 85],
            [224, 64, 32, 16, 14, 4, 2, 1],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x02,
                tile_type: TileType::ConveyR,
            },
            LevelInfo {
                attr: 0x15,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampL,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 6: Entrance to Hades
    LevelData {
        title: "Entrance to Hades",
        map: [0, 5, 0, 14],
        data: [
            3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 0, 0, 4, 0, 4, 4, 4,
            4, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 4, 0, 4, 0,
            4, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 4,
            0, 4, 0, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4,
            0, 0, 4, 0, 4, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 4, 4, 4, 0, 0, 4, 0, 4, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 5, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3,
            0, 0, 0, 0, 0, 4, 0, 0, 0, 4, 0, 0, 4, 0, 0, 4, 4, 0, 0, 4, 4, 4, 0, 0, 4, 0, 0, 4, 0,
            0, 3, 3, 0, 0, 0, 0, 0, 4, 4, 0, 4, 4, 0, 4, 0, 4, 0, 4, 0, 4, 0, 0, 4, 0, 0, 4, 0, 4,
            0, 4, 0, 0, 3, 3, 0, 0, 0, 0, 0, 4, 0, 4, 0, 4, 0, 4, 0, 4, 0, 4, 4, 0, 0, 0, 4, 0, 0,
            4, 0, 4, 0, 4, 0, 0, 3, 3, 0, 0, 0, 0, 0, 4, 0, 5, 0, 4, 0, 4, 0, 4, 0, 4, 0, 4, 0, 0,
            4, 0, 0, 4, 4, 4, 0, 4, 0, 0, 3, 3, 0, 0, 0, 0, 0, 4, 0, 0, 0, 4, 0, 0, 4, 0, 0, 4, 0,
            4, 0, 0, 4, 0, 0, 4, 0, 4, 0, 4, 4, 4, 3, 3, 0, 0, 0, 0, 0, 5, 0, 0, 0, 5, 0, 0, 5, 0,
            0, 5, 0, 5, 0, 0, 5, 0, 0, 5, 0, 5, 0, 0, 5, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            [187, 187, 56, 187, 187, 187, 131, 187],
            [160, 20, 130, 80, 10, 65, 40, 5],
            [191, 92, 88, 48, 40, 88, 72, 48],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x67,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x43,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x143,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x62,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 7: Cuckoo's Nest
    LevelData {
        title: "Cuckoo's Nest",
        map: [0, 0, 2, 8],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 4, 4, 4, 4, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 4, 4, 4, 4, 4, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 4, 4, 4, 4,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4,
            4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        gfx: [
            GFX_SPACE,
            [32, 24, 169, 219, 126, 126, 60, 90],
            GFX_SPACE,
            [255, 96, 14, 240, 3, 60, 199, 56],
            [4, 3, 201, 216, 48, 54, 35, 1],
            [3, 0, 12, 0, 48, 0, 192, 0],
            [194, 52, 11, 68, 136, 11, 48, 8],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyR,
            },
            LevelInfo {
                attr: 0x26,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x06,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 1,
        item: [239, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 8: Inside the MegaTrunk
    LevelData {
        title: "Inside the MegaTrunk",
        map: [12, 7, 3, 9],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 4, 4, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 4, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 4, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 4, 4, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 6, 0, 0, 6,
            0, 0, 6, 0, 0, 3, 4, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6,
            0, 0, 6, 0, 0, 6, 0, 0, 3, 0, 0, 0, 0, 0, 4, 4, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 6, 0, 0, 6, 0, 0, 6, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 6, 0, 0, 6, 0, 0, 6, 0, 0, 3, 0, 0, 0, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 6, 0, 0, 6, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 6, 0, 0, 6, 0, 0, 3, 4, 0, 0, 0, 0, 0, 0, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 6, 0, 0, 6, 0, 0, 6, 0, 0, 3, 0, 0, 0, 0, 0,
            0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 6, 0, 0, 6, 0, 0, 3, 0, 0,
            0, 0, 0, 4, 4, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            [171, 171, 173, 170, 170, 174, 85, 85],
            [245, 250, 191, 31, 38, 20, 34, 16],
            [64, 0, 16, 0, 4, 0, 1, 0],
            [110, 116, 56, 30, 110, 116, 56, 30],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyR,
            },
            LevelInfo {
                attr: 0x26,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampL,
            },
            LevelInfo {
                attr: 0x06,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 9: On a Branch Over the Drive
    LevelData {
        title: "On a Branch Over the Drive",
        map: [13, 8, 4, 10],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 6, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 6, 6,
            4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 6, 6, 6, 6, 0, 0, 0, 0, 5, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 6, 6, 3, 6, 6, 6, 0, 6, 3, 6, 6, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 6, 6, 6, 0, 0, 0, 6, 3, 6, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 6,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        gfx: [
            GFX_SPACE,
            [48, 60, 79, 67, 130, 134, 228, 252],
            GFX_SPACE,
            [9, 18, 10, 31, 228, 8, 8, 8],
            [31, 243, 225, 96, 48, 44, 64, 128],
            [5, 2, 4, 8, 80, 32, 64, 128],
            [66, 41, 84, 38, 135, 35, 42, 4],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x17,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x10,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x12,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x12,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x17,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x14,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 1,
        item: [357, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 10: The Front Door
    LevelData {
        title: "The Front Door",
        map: [0, 9, 5, 11],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        gfx: [
            GFX_SPACE,
            [12, 28, 28, 30, 27, 63, 120, 255],
            GFX_SPACE,
            [32, 16, 14, 193, 48, 9, 198, 32],
            [255, 170, 119, 170, 119, 170, 85, 170],
            [192, 64, 176, 80, 172, 84, 171, 85],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x57,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x50,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x72,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x57,
                tile_type: TileType::RampL,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 1,
        item: [139, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 11: The Hall
    LevelData {
        title: "The Hall",
        map: [0, 10, 0, 20],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 5, 0, 0, 0, 5, 0, 0, 0, 0, 5, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            [32, 16, 14, 193, 48, 9, 198, 32],
            [192, 192, 48, 48, 12, 12, 3, 3],
            [136, 169, 169, 187, 191, 191, 191, 94],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyR,
            },
            LevelInfo {
                attr: 0x72,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampL,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 12: Tree Top
    LevelData {
        title: "Tree Top",
        map: [0, 0, 8, 13],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 6, 6, 0, 6, 6, 0, 3, 0, 0, 4, 5, 0, 0, 0, 3,
            0, 0, 0, 0, 0, 4, 4, 0, 0, 0, 0, 0, 0, 6, 0, 6, 6, 0, 6, 6, 6, 0, 0, 3, 0, 0, 0, 0, 5,
            0, 0, 3, 0, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 6, 0, 0, 0, 0, 3, 0, 0,
            0, 0, 0, 4, 4, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        gfx: [
            GFX_SPACE,
            [30, 45, 55, 123, 109, 94, 184, 192],
            GFX_SPACE,
            [165, 40, 82, 85, 85, 73, 162, 181],
            [170, 85, 170, 88, 48, 16, 16, 8],
            [64, 0, 16, 0, 4, 0, 1, 0],
            [137, 74, 18, 52, 24, 52, 82, 145],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyR,
            },
            LevelInfo {
                attr: 0x26,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampL,
            },
            LevelInfo {
                attr: 0x02,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 3,
        item: [112, 150, 435, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 13: Out on a limb
    LevelData {
        title: "Out on a limb",
        map: [0, 12, 9, 10],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 4, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 4, 0, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 4, 5, 5, 5, 5, 5, 5, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0,
            4, 0, 0, 0, 0, 4, 5, 5, 5, 5, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 0, 0, 0, 0, 0, 0,
        ],
        gfx: [
            GFX_SPACE,
            [96, 184, 190, 93, 90, 53, 42, 21],
            GFX_SPACE,
            [7, 255, 252, 56, 24, 16, 32, 0],
            [1, 30, 6, 122, 26, 232, 104, 160],
            [1, 129, 6, 88, 32, 64, 136, 130],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x02,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x02,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 2,
        item: [37, 194, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 14: Rescue Esmerelda
    LevelData {
        title: "Rescue Esmerelda",
        map: [20, 44, 39, 15],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0,
            0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            3, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 2, 2, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 4, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 3, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 3, 3, 3,
            3, 3, 0, 0, 4, 3, 3, 3, 3, 3, 0, 0, 4, 3, 3, 3, 3, 3, 0, 0, 3, 3, 3, 3, 3, 3, 0, 0, 4,
            3, 3, 3, 3, 3, 0, 0, 5, 3, 3, 3, 3, 3, 0, 0, 5, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 4, 3, 3, 3, 3, 3, 0, 0, 5, 3, 3, 3, 3, 3, 0, 0, 5, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 4, 3, 3, 3, 3, 3, 0, 0, 5, 3, 3, 3, 3, 3, 0, 0, 5, 3, 3, 3, 3, 3, 3, 0,
            0, 0, 0, 0, 0, 0, 0, 4, 0, 3, 3, 3, 3, 3, 0, 0, 5, 3, 3, 3, 3, 3, 0, 0, 5, 3, 3, 3, 3,
            3, 3, 3, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 3, 3, 3, 3, 0, 0, 5, 3, 3, 3, 3, 3, 0, 0, 5, 3,
            3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 4, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 4, 0, 0, 0, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            [255, 73, 73, 73, 73, 73, 73, 255],
            [241, 170, 248, 170, 0, 238, 0, 187],
            [238, 0, 187, 0, 238, 0, 187, 0],
            [3, 3, 12, 12, 49, 50, 196, 200],
            [209, 226, 196, 200, 209, 226, 196, 200],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x27,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x20,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x26,
                tile_type: TileType::ConveyR,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x27,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x2d,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 2,
        item: [90, 122, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 15: I'm sure I've seen this before..
    LevelData {
        title: "I'm sure I've seen this before..",
        map: [0, 14, 0, 16],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3,
            3, 3, 4, 0, 0, 3, 3, 3, 4, 0, 0, 3, 3, 3, 3, 3, 4, 0, 0, 3, 3, 3, 4, 0, 0, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 5, 0, 0, 3, 3, 3, 5, 0, 0, 3, 3, 3, 3, 3, 5, 0, 0, 3, 3, 3, 5, 0, 0, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 3, 3, 3, 5, 0, 0, 3, 3, 3, 3, 3, 5, 0, 0, 3, 3, 3, 5,
            0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 3, 3, 3, 5, 0, 0, 3, 3, 3, 3, 3, 5, 0, 0, 3,
            3, 3, 5, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 3, 3, 3, 5, 0, 0, 3, 3, 3, 3, 3, 5,
            0, 0, 3, 3, 3, 5, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 3, 3, 3, 5, 0, 0, 3, 3, 3,
            3, 3, 5, 0, 0, 3, 3, 3, 5, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            [24, 36, 24, 44, 94, 94, 231, 102],
            GFX_SPACE,
            [102, 102, 102, 0, 102, 102, 102, 102],
            [128, 64, 32, 80, 72, 84, 82, 85],
            [81, 85, 84, 85, 21, 85, 69, 85],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x17,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x10,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x23,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x14,
                tile_type: TileType::RampL,
            },
            LevelInfo {
                attr: 0x14,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 1,
        item: [159, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 16: We must perform a Quirkafleeg
    LevelData {
        title: "We must perform a Quirkafleeg",
        map: [49, 15, 0, 17],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3,
            3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 4, 6, 6, 6, 6, 6, 6, 6, 6,
            6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            [24, 36, 24, 44, 94, 94, 231, 102],
            GFX_SPACE,
            [39, 246, 0, 220, 209, 4, 119, 128],
            [51, 187, 221, 204, 85, 153, 221, 238],
            [128, 64, 32, 48, 168, 100, 34, 17],
            [64, 228, 78, 68, 68, 68, 238, 255],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyR,
            },
            LevelInfo {
                attr: 0x15,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x70,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampL,
            },
            LevelInfo {
                attr: 0x05,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 1,
        item: [159, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 17: Up on the Battlements
    LevelData {
        title: "Up on the Battlements",
        map: [0, 16, 0, 18],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3,
            3, 3, 4, 0, 0, 3, 3, 3, 4, 0, 0, 2, 2, 2, 2, 2, 4, 0, 0, 3, 3, 3, 4, 0, 0, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 5, 0, 0, 3, 3, 3, 5, 0, 0, 3, 3, 3, 3, 3, 5, 0, 0, 3, 3, 3, 5, 0, 0, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 3, 3, 3, 5, 0, 0, 3, 3, 3, 3, 3, 5, 0, 0, 3, 3, 3, 5,
            0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 3, 3, 3, 5, 0, 0, 3, 3, 3, 3, 3, 5, 0, 0, 3,
            3, 3, 5, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 3, 3, 3, 5, 0, 0, 3, 3, 3, 3, 3, 5,
            0, 0, 3, 3, 3, 5, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 3, 3, 3, 5, 0, 0, 3, 3, 3,
            3, 3, 5, 0, 0, 3, 3, 3, 5, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            [24, 36, 24, 44, 94, 94, 231, 102],
            [40, 170, 10, 0, 85, 85, 85, 255],
            [0, 127, 127, 99, 107, 99, 127, 127],
            [128, 192, 224, 176, 144, 148, 214, 119],
            [74, 42, 26, 72, 108, 106, 41, 136],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x02,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x16,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::RampL,
            },
            LevelInfo {
                attr: 0x40,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 1,
        item: [159, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 18: On the Roof
    LevelData {
        title: "On the Roof",
        map: [0, 17, 0, 47],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 4, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 5, 4, 0, 0, 3, 3,
            3, 3, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 3, 3, 4, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 2, 2, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            [1, 2, 5, 10, 84, 40, 48, 72],
            [240, 240, 240, 255, 255, 0, 0, 255],
            [17, 248, 7, 8, 240, 15, 208, 63],
            [128, 192, 224, 208, 88, 156, 222, 205],
            [85, 153, 221, 204, 85, 153, 221, 204],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x12,
                tile_type: TileType::ConveyR,
            },
            LevelInfo {
                attr: 0x46,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampL,
            },
            LevelInfo {
                attr: 0x06,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 1,
        item: [409, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 19: The Forgotten Abbey
    LevelData {
        title: "The Forgotten Abbey",
        map: [0, 5, 0, 48],
        data: [
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0,
            0, 7, 0, 0, 0, 0, 0, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 0, 0, 2, 2, 2, 2,
            2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 3,
            3, 3, 3, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 3, 3, 4, 4, 0, 0, 0, 0, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 3, 3, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            [24, 36, 219, 219, 36, 24, 24, 24],
            [112, 85, 0, 187, 170, 170, 170, 170],
            [68, 170, 17, 68, 17, 170, 68, 17],
            [255, 255, 242, 36, 64, 2, 0, 136],
            [68, 170, 17, 68, 17, 170, 68, 17],
            [128, 64, 224, 48, 168, 212, 34, 137],
            [24, 60, 126, 153, 153, 126, 66, 60],
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x17,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x35,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x35,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampL,
            },
            LevelInfo {
                attr: 0x02,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 1,
        item: [98, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 20: Ballroom East
    LevelData {
        title: "Ballroom East",
        map: [26, 11, 0, 21],
        data: [
            3, 3, 0, 0, 4, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 3, 3, 0, 0, 4, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 4, 0, 0, 0, 0, 0, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 3, 3, 0, 0,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            [68, 68, 255, 17, 17, 255, 85, 170],
            [170, 85, 34, 68, 34, 68, 34, 68],
            [68, 68, 255, 17, 17, 255, 85, 170],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x17,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x06,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x17,
                tile_type: TileType::SolidFloor,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 21: Ballroom West
    LevelData {
        title: "Ballroom West",
        map: [27, 20, 0, 22],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 4, 4, 4, 4, 4, 0, 0,
            0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 5, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 2, 2,
            2, 2, 2, 2, 2, 2, 2, 2, 2, 0, 0, 0, 0, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            [4, 4, 174, 174, 162, 66, 66, 238],
            [255, 255, 255, 170, 85, 24, 24, 24],
            [17, 34, 136, 17, 68, 136, 34, 68],
            [170, 168, 173, 175, 32, 170, 85, 85],
            [192, 192, 48, 176, 12, 12, 3, 11],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x06,
                tile_type: TileType::ConveyR,
            },
            LevelInfo {
                attr: 0x43,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x62,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampL,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 7,
        item: [401, 402, 404, 406, 407, 409, 411, 0, 0, 0, 0, 0],
    },
    // Level 22: To the Kitchens                                Main Stairway
    LevelData {
        title: "To the Kitchens                                Main Stairway",
        map: [28, 21, 0, 23],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 5, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 3, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 4, 0, 0, 0, 5, 0, 0, 4, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 3, 3, 4, 4, 4,
            4, 4, 4, 3, 0, 4, 4, 0, 0, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 3, 3,
            0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 4, 4, 5, 0,
            0, 3, 3, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            [64, 160, 240, 248, 252, 122, 37, 2],
            [240, 170, 120, 255, 170, 85, 170, 85],
            [0, 21, 191, 21, 0, 81, 251, 81],
            [255, 255, 0, 255, 0, 0, 0, 0],
            [192, 128, 48, 32, 12, 8, 3, 2],
            [24, 90, 189, 25, 126, 153, 36, 36],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x17,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x10,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x53,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x72,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x15,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x17,
                tile_type: TileType::RampL,
            },
            LevelInfo {
                attr: 0x15,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 2,
        item: [201, 290, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 23: The Kitchen
    LevelData {
        title: "The Kitchen",
        map: [0, 22, 0, 24],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 0, 0, 4, 4, 4, 4, 0, 0, 4, 4, 4,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 0, 0,
            4, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 3, 3, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 3, 3,
            3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3,
            3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            5, 0, 0, 0, 0, 0, 0, 4, 4, 4, 0, 0, 4, 4, 4, 4, 0, 0, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4,
            4, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 5, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            [66, 165, 90, 36, 36, 90, 165, 66],
            [254, 1, 125, 133, 129, 129, 129, 1],
            [3, 0, 12, 0, 48, 0, 192, 0],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x15,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 24: West of Kitchen
    LevelData {
        title: "West of Kitchen",
        map: [30, 23, 0, 25],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0,
            0, 0, 0, 4, 0, 0, 0, 0, 4, 4, 4, 4, 4, 0, 0, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 5, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 4, 4, 4, 3, 3,
            3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 0, 0, 0, 0, 4, 4, 0, 0, 0, 0, 0,
            0, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 0, 0,
            2, 2, 2, 2, 2, 0, 0, 4, 4, 4, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            [240, 85, 170, 85, 85, 170, 42, 8],
            [9, 66, 144, 36, 9, 66, 144, 36],
            [255, 189, 165, 165, 165, 66, 0, 0],
            [192, 64, 176, 80, 172, 84, 171, 85],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x02,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x42,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x05,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampL,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 25: Cold Store
    LevelData {
        title: "Cold Store",
        map: [31, 24, 0, 51],
        data: [
            0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0,
            0, 0, 0, 0, 0, 0, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            5, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 4, 4, 4, 4, 4, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 4, 4,
            4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3,
            3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3,
            3, 3, 3, 3, 4, 4, 4, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4,
            4, 0, 0, 0, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            [112, 140, 114, 250, 239, 173, 37, 33],
            GFX_SPACE,
            [146, 82, 74, 73, 41, 37, 164, 146],
            [255, 255, 85, 170, 85, 170, 0, 0],
            [32, 34, 20, 216, 27, 40, 68, 4],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x17,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x10,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x42,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x15,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x17,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 4,
        item: [67, 168, 262, 358, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 26: East Wall Base
    LevelData {
        title: "East Wall Base",
        map: [32, 0, 20, 27],
        data: [
            3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 4, 3, 3, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 4, 0, 0, 0, 3, 3, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 3,
            3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 4, 0, 0, 0, 0, 0,
            0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0,
            0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 4, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 3, 3, 0, 0, 0, 4, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 4, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 4, 3, 3, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 4, 0, 0, 0, 0, 0, 3, 3, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            [89, 37, 38, 217, 41, 214, 84, 150],
            [91, 164, 164, 85, 10, 0, 0, 0],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x46,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x05,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 27: The Chapel
    LevelData {
        title: "The Chapel",
        map: [33, 26, 21, 28],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 0, 0, 0, 0, 4, 3, 3, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 3, 0, 0, 0, 0, 4, 3, 3, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 3, 3, 0, 0, 0, 0, 4, 3,
            3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 3, 3, 3, 0, 0, 0,
            0, 4, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 3, 3, 3, 3,
            0, 0, 0, 0, 4, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 4, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            [16, 48, 56, 108, 198, 198, 108, 16],
            GFX_SPACE,
            [168, 37, 0, 37, 168, 64, 221, 64],
            [73, 73, 73, 73, 73, 73, 73, 73],
            [3, 0, 12, 0, 48, 0, 192, 0],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x26,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x15,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampRC,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 1,
        item: [221, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 28: First Landing
    LevelData {
        title: "First Landing",
        map: [34, 27, 22, 29],
        data: [
            3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 3, 0, 0, 0,
            0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 3, 3,
            0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0,
            0, 3, 3, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            5, 0, 0, 0, 3, 3, 0, 0, 0, 6, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 5, 0, 0, 0, 0, 3, 3, 0, 0, 6, 6, 6, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 6, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 6, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 6, 0, 0, 3, 3, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 3, 3,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0,
            0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0,
            0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3,
            3, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 3, 4, 3, 4, 3, 4, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 4, 4, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            [34, 85, 0, 85, 136, 85, 0, 34],
            [255, 170, 85, 128, 93, 148, 93, 128],
            [3, 3, 12, 12, 48, 48, 192, 192],
            [126, 129, 165, 153, 153, 165, 129, 126],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x16,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x126,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 29: The Nightmare Room
    LevelData {
        title: "The Nightmare Room",
        map: [0, 28, 0, 30],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0,
            0, 0, 4, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 4,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 3, 3, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3,
            3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 4, 0,
            0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0,
            0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            [172, 174, 1, 173, 173, 2, 172, 88],
            [165, 255, 90, 255, 255, 170, 85, 170],
            [0, 42, 84, 0, 0, 162, 69, 0],
            [255, 165, 82, 36, 66, 34, 64, 4],
            [128, 192, 160, 240, 248, 92, 186, 255],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x02,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x63,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampL,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 1,
        item: [314, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 30: The Banyan Tree
    LevelData {
        title: "The Banyan Tree",
        map: [36, 29, 24, 31],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 4, 4, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 4, 4, 4, 4,
            4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 3, 0,
            0, 4, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0,
            0, 0, 0, 0, 4, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 5, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 3, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 5, 3, 0, 0, 3, 0, 0, 3, 0, 0, 3, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 3, 0, 0, 3, 0, 0, 3, 0, 0, 3, 0, 0, 3, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 4, 4, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 4, 4, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            [5, 56, 69, 130, 130, 130, 68, 56],
            GFX_SPACE,
            [74, 41, 37, 73, 146, 164, 37, 148],
            [0, 162, 0, 0, 0, 70, 0, 147],
            [3, 0, 12, 0, 48, 0, 192, 0],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x26,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x10,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 1,
        item: [456, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 31: Swimming Pool
    LevelData {
        title: "Swimming Pool",
        map: [37, 30, 0, 53],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 5, 3, 3, 3, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 5, 3, 3, 3, 3, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 4, 4, 5, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            [112, 32, 32, 80, 80, 136, 136, 136],
            GFX_SPACE,
            [68, 68, 187, 68, 68, 68, 187, 68],
            GFX_SPACE,
            [3, 3, 15, 15, 63, 63, 255, 255],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x72,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x51,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x57,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 1,
        item: [356, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 32: Halfway up the East Wall
    LevelData {
        title: "Halfway up the East Wall",
        map: [38, 0, 26, 33],
        data: [
            3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 5, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 4, 3, 3, 3, 5, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 3, 5,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0,
            0, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 4,
            0, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3,
            0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 3, 3, 0, 0, 0, 4, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 3, 3, 4, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 4, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 4, 3, 3, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            [51, 17, 68, 204, 51, 17, 68, 204],
            [255, 255, 90, 153, 189, 90, 60, 90],
            [128, 192, 224, 112, 184, 28, 78, 199],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyR,
            },
            LevelInfo {
                attr: 0x17,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x05,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampLC,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 33: The Bathroom
    level! {
        title: "The Bathroom",
        exits { above: none, right: none, below: none, left: 34 },
        tiles {
            0: Space   attr 0x07  gfx *;
            1: Item    attr 0x00  gfx [31, 4, 10, 119, 135, 177, 170, 10];
            2: ConveyL attr 0x75  gfx [165, 0, 0, 0, 0, 0, 0, 255];
            3: Solid   attr 0x16  gfx [31, 170, 0, 85, 248, 85, 0, 170];
            4: Floor   attr 0x26  gfx [0, 64, 9, 100, 146, 45, 150, 255];
            5: RampR   attr 0x07  gfx [3, 0, 12, 0, 48, 0, 192, 0];
            6: Space   attr 0x00  gfx *;
            7: Space   attr 0x00  gfx *;
            8: Space   attr 0x00  gfx *;
            9: Space   attr 0x00  gfx *;
        },
        grid {
            "33............................33",
            "33............................33",
            "33............................33",
            "..............................33",
            "..............................33",
            "44444444444444..5344444444444433",
            "3..............5.3............33",
            "3.............5..3............33",
            "3............5...3............33",
            "3...........5....3............33",
            "3..........5.....3............33",
            "3.........5......3............33",
            "3........5.......3............33",
            "......444.....................33",
            "....................2222......33",
            "44444444444444444444444444444433",
        },
        items [439],
    },
    // Level 34: Top Landing
    level! {
        title: "Top Landing",
        exits { above: 40, right: 33, below: 28, left: 35 },
        tiles {
            0: Space   attr 0x07  gfx *;
            1: Item    attr 0x00  gfx [24, 36, 164, 202, 149, 10, 21, 10];
            2: ConveyL attr 0x00  gfx *;
            3: Solid   attr 0x32  gfx [105, 144, 144, 105, 150, 105, 105, 150];
            4: Floor   attr 0x06  gfx [255, 170, 85, 255, 0, 0, 0, 0];
            5: RampR   attr 0x07  gfx [7, 2, 60, 8, 112, 32, 192, 128];
            6: Space   attr 0x00  gfx *;
            7: Space   attr 0x00  gfx *;
            8: Space   attr 0x00  gfx *;
            9: Space   attr 0x00  gfx *;
        },
        grid {
            "33333333333333333333333333333333",
            "33333333333333333333333333333333",
            "33............................33",
            "33..............................",
            "334444..4444..4444444444........",
            "33.....................533333333",
            "33....................5.......33",
            "33...................5........33",
            "334444..4444..4444445.........33",
            "33.................5..........33",
            "33................5...........33",
            "33...............5............33",
            "334444..4444..444.............33",
            "................................",
            "................................",
            "44444444444444444444..4444444444",
        },
        items [290],
    },
    // Level 35: Master Bedroom
    LevelData {
        title: "Master Bedroom",
        map: [41, 34, 29, 36],
        data: [
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 3, 3, 3, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 3, 3, 3, 2, 2, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 5, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            [85, 85, 85, 85, 81, 95, 64, 170],
            [0, 81, 251, 81, 0, 170, 191, 170],
            [255, 107, 181, 0, 173, 0, 74, 0],
            [192, 64, 176, 0, 172, 0, 83, 0],
            [0, 0, 0, 0, 124, 254, 127, 62],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x51,
                tile_type: TileType::ConveyR,
            },
            LevelInfo {
                attr: 0x63,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x06,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampL,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 36: A bit of tree
    LevelData {
        title: "A bit of tree",
        map: [42, 35, 30, 37],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 3, 3, 0, 0, 0,
            0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 4, 4, 0, 0, 0, 0,
            0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 4, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 4, 4, 0, 3, 3, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0,
            6, 4, 4, 4, 4, 4, 4, 0, 0, 0, 0, 0, 0, 3, 3, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 4, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 4, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 4,
            4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 3,
            3, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            [214, 107, 102, 219, 105, 107, 217, 109],
            [173, 82, 41, 0, 1, 2, 0, 0],
            [3, 8, 36, 16, 64, 32, 128, 128],
            [21, 0, 170, 85, 170, 0, 21, 10],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x36,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x02,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 37: Orangery
    LevelData {
        title: "Orangery",
        map: [43, 36, 31, 55],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0,
            0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0,
            5, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 5, 0, 3, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4,
            2, 2, 2, 2, 0, 0, 5, 0, 0, 3, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 4, 4, 4, 4, 0, 5, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0,
            0, 0, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        gfx: [
            GFX_SPACE,
            [2, 20, 46, 85, 42, 69, 42, 20],
            [198, 170, 168, 42, 89, 36, 0, 0],
            [21, 85, 85, 36, 37, 85, 73, 34],
            [165, 74, 36, 2, 4, 0, 2, 0],
            [1, 2, 4, 0, 16, 32, 64, 128],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x46,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x26,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x05,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 3,
        item: [60, 208, 422, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 38: Priests' Hole
    LevelData {
        title: "Priests' Hole",
        map: [59, 0, 32, 39],
        data: [
            3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 4, 4, 0, 0, 0, 0, 4, 4, 3, 3, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 3,
            3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 4, 0, 0, 0, 0,
            0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0,
            0, 0, 0, 4, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3,
            0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 3, 3, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 4, 4, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 4, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 4, 0, 0, 3, 3, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        gfx: [
            GFX_SPACE,
            [191, 191, 187, 177, 187, 187, 191, 191],
            GFX_SPACE,
            [34, 17, 68, 136, 34, 17, 68, 136],
            [85, 85, 93, 215, 112, 0, 0, 0],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x52,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x06,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 1,
        item: [73, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 39: Emergency Generator
    LevelData {
        title: "Emergency Generator",
        map: [14, 38, 0, 40],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 4, 4, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 4, 4, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 4, 4, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 4, 4,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 4, 4, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0,
            0, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 4, 4, 0, 0, 0, 0, 0, 6, 0, 0,
            0, 0, 0, 0, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 4, 4, 0, 0, 0, 0, 0,
            6, 0, 0, 0, 0, 0, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 3, 3, 3, 3, 0,
            0, 0, 0, 6, 0, 0, 0, 0, 0, 3, 3, 0, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 0,
            3, 3, 0, 0, 0, 0, 6, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 0, 0, 0, 6, 0, 0, 0, 0, 3, 3, 3, 3, 0, 3, 3, 3, 3, 0, 3, 3, 3, 3, 0,
            3, 3, 3, 3, 0, 3, 3, 3, 3, 0, 0, 0, 6, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 6, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            [170, 84, 170, 84, 40, 16, 40, 16],
            [191, 21, 0, 81, 251, 81, 0, 21],
            [102, 102, 102, 102, 102, 102, 102, 102],
            [3, 0, 12, 0, 48, 0, 192, 0],
            [255, 63, 3, 31, 127, 31, 3, 63],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x17,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x26,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x63,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x57,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x17,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x15,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 40: Dr Jones will never believe this
    LevelData {
        title: "Dr Jones will never believe this",
        map: [16, 39, 0, 41],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 4, 4, 4, 4,
            4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 3, 3, 3, 3, 0, 6, 4,
            4, 4, 0, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3,
            3, 3, 0, 0, 4, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4,
            4, 4, 0, 0, 3, 4, 0, 0, 3, 3, 3, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 0, 0, 0,
            0, 4, 4, 4, 4, 0, 0, 3, 0, 0, 4, 3, 3, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 3, 3, 4, 4, 0, 0, 3, 4, 0, 0, 3, 3, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 4, 0, 0, 0, 3, 3, 4, 4, 0, 0, 3, 0, 0, 4, 3, 0, 0, 0, 4, 0, 0, 0, 5, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 3, 4, 4, 0, 0, 3, 4, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 3, 4, 4, 0, 0, 0, 0, 0, 4, 3, 0, 0, 0, 0, 4,
            0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 4, 3, 0, 0,
            0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 4, 4, 0, 0, 0, 0, 4,
            3, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
            2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
        ],
        gfx: [
            GFX_SPACE,
            [240, 240, 120, 184, 76, 50, 13, 3],
            [165, 0, 165, 0, 170, 255, 255, 85],
            [17, 68, 34, 136, 17, 68, 34, 136],
            [254, 85, 42, 170, 85, 170, 170, 255],
            [64, 144, 36, 72, 18, 36, 9, 2],
            [1, 4, 34, 8, 17, 68, 34, 136],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x46,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x37,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x02,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x05,
                tile_type: TileType::RampL,
            },
            LevelInfo {
                attr: 0x03,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 1,
        item: [243, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 41: The Attic
    LevelData {
        title: "The Attic",
        map: [0, 40, 34, 42],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 5, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 4, 3, 4, 4, 4, 4, 4, 4,
            3, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 4, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 0, 0, 0, 0, 2, 2, 2, 2, 0, 0, 4, 4, 3, 3,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 3, 3, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 3, 3, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 4, 0, 0, 0, 0, 5, 0, 0, 0, 0, 5, 0, 0, 0,
            5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 4, 4, 3, 4, 4, 3, 4, 4, 4, 3,
            4, 4, 3, 4, 4, 4, 4, 3, 4, 4, 4, 4, 4, 4, 3, 4, 4, 3, 4,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            [240, 170, 60, 170, 85, 170, 85, 170],
            [238, 17, 108, 146, 17, 201, 34, 156],
            [206, 255, 0, 231, 0, 127, 0, 251],
            [36, 18, 68, 170, 85, 170, 91, 255],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x02,
                tile_type: TileType::ConveyR,
            },
            LevelInfo {
                attr: 0x36,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x26,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 42: Under the Roof
    LevelData {
        title: "Under the Roof",
        map: [47, 41, 36, 43],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6,
            6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 6, 0, 0, 6, 6, 6, 6, 0, 0, 6,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 6, 6, 6, 0, 6, 6, 6, 6,
            0, 6, 6, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            6, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0,
            0, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 0, 0, 3, 3, 0, 0, 0, 0, 0, 4, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 4, 4, 4, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 4, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 4, 3, 3, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3,
            3, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            [165, 170, 189, 102, 102, 102, 102, 102],
            [102, 182, 109, 187, 102, 185, 109, 182],
            [181, 170, 85, 74, 37, 66, 1, 2],
            [1, 2, 4, 40, 16, 40, 64, 128],
            [102, 170, 95, 188, 99, 172, 107, 164],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x17,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x16,
                tile_type: TileType::ConveyR,
            },
            LevelInfo {
                attr: 0x36,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x14,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x17,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x165,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 43: Conservatory Roof
    LevelData {
        title: "Conservatory Roof",
        map: [0, 42, 37, 0],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 6, 0, 0, 6, 0, 0, 6, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 4, 4, 2, 2, 2, 2, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        gfx: [
            GFX_SPACE,
            [24, 24, 248, 60, 126, 96, 96, 126],
            GFX_SPACE,
            [247, 239, 0, 0, 0, 102, 102, 0],
            [172, 83, 42, 208, 138, 36, 34, 4],
            [1, 2, 4, 16, 8, 32, 64, 128],
            [218, 213, 127, 46, 17, 31, 10, 27],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x70,
                tile_type: TileType::ConveyR,
            },
            LevelInfo {
                attr: 0x05,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x03,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 4,
        item: [278, 281, 284, 287, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 44: On top of the house
    LevelData {
        title: "On top of the house",
        map: [0, 0, 38, 14],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 4, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 5, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 5, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 4, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 5, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 4, 0, 3, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 4,
            0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 5, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 3, 4, 0, 3, 3, 3, 0, 0, 3, 0, 0, 3, 5, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 3, 4, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 3, 4, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        gfx: [
            GFX_SPACE,
            [0, 0, 24, 20, 26, 53, 107, 208],
            GFX_SPACE,
            [81, 170, 0, 170, 21, 170, 0, 170],
            [160, 64, 128, 0, 0, 0, 0, 0],
            [1, 3, 6, 13, 26, 52, 104, 208],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x17,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x10,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x93,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x16,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x17,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 1,
        item: [146, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 45: Under the Drive
    LevelData {
        title: "Under the Drive",
        map: [4, 46, 0, 6],
        data: [
            3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 4, 4, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3,
            3, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
            2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 0, 0,
            0, 6, 0, 0, 0, 0, 6, 0, 0, 0, 6, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            [224, 170, 248, 0, 255, 255, 102, 102],
            [16, 42, 85, 160, 16, 32, 16, 8],
            [255, 255, 165, 88, 36, 66, 32, 0],
            [128, 64, 160, 80, 168, 84, 170, 85],
            [24, 24, 20, 34, 34, 85, 17, 40],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x02,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x14,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x06,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampL,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 46: Tree Root
    LevelData {
        title: "Tree Root",
        map: [3, 47, 0, 45],
        data: [
            3, 3, 3, 3, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 3, 3, 3, 3, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 3, 3, 3, 3, 0, 0, 3, 3, 3, 3, 0,
            0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 0, 0, 3, 3, 3, 3, 0, 0, 3, 3,
            3, 3, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 0, 0, 3, 3, 3, 3, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 0, 0, 3, 3,
            3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3,
            3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            5, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            0, 0, 5, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 5, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 5, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 6, 0, 0, 0, 6,
            0, 0, 0, 0, 0, 6, 0, 0, 5, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            [2, 29, 34, 94, 190, 124, 56, 16],
            [238, 170, 56, 255, 255, 16, 16, 56],
            [102, 153, 36, 36, 119, 136, 141, 114],
            [255, 255, 0, 0, 0, 0, 0, 0],
            [3, 2, 13, 2, 49, 8, 213, 34],
            [28, 42, 95, 125, 190, 254, 210, 124],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x12,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x06,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x03,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x02,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 2,
        item: [106, 157, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 47: Nomen Luni
    LevelData {
        title: "Nomen Luni",
        map: [0, 18, 42, 0],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 4, 0, 0, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 4, 4, 4, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 3,
            3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0,
            0, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 4, 0, 0, 0, 3, 3, 0, 0, 0,
            0, 3, 3, 3, 3, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 4, 3, 3,
            0, 0, 0, 3, 0, 4, 4, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0,
            0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 3,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            [170, 112, 170, 108, 177, 95, 170, 85],
            [255, 34, 68, 136, 85, 34, 0, 0],
            [3, 0, 12, 0, 52, 10, 196, 0],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x163,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x15,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 48: The Wine Cellar
    LevelData {
        title: "The Wine Cellar",
        map: [51, 19, 0, 50],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 3, 3,
            3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 4, 0,
            0, 4, 0, 0, 0, 0, 0, 4, 4, 4, 4, 4, 4, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 0, 0, 0, 0, 0, 4, 0, 0, 4, 0, 0, 0, 0, 4, 4, 4, 4, 4, 4, 4, 3, 3, 3, 3, 3, 3, 3,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3,
            3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 4, 0, 0, 4, 0, 0, 0, 4, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 6, 0, 0, 0, 6, 0, 0,
            0, 0, 0, 0, 5, 2, 2, 2, 2, 2, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 5, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            [0, 25, 249, 31, 0, 25, 255, 31],
            [170, 85, 170, 85, 170, 85, 170, 85],
            [10, 65, 40, 5, 160, 20, 130, 80],
            [255, 24, 231, 16, 199, 56, 0, 0],
            [3, 3, 13, 14, 53, 58, 213, 234],
            [36, 36, 36, 90, 219, 189, 195, 126],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x15,
                tile_type: TileType::ConveyR,
            },
            LevelInfo {
                attr: 0x51,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x02,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x06,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 6,
        item: [156, 228, 252, 322, 348, 420, 0, 0, 0, 0, 0, 0],
    },
    // Level 49: Watch Tower
    LevelData {
        title: "Watch Tower",
        map: [0, 0, 16, 0],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 2, 2, 2, 2, 2,
            2, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 6, 3, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 4, 3, 3, 3, 3, 3, 3, 3,
            3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 3, 3, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 4, 4, 0, 0, 3,
            3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0,
            0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3,
            3, 0, 0, 4, 4, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        gfx: [
            GFX_SPACE,
            [116, 56, 102, 191, 191, 157, 66, 60],
            [246, 255, 231, 0, 0, 0, 0, 0],
            [170, 85, 85, 170, 85, 170, 170, 85],
            [255, 255, 170, 85, 170, 85, 0, 0],
            [1, 2, 4, 8, 16, 32, 64, 128],
            [70, 137, 137, 54, 72, 131, 132, 104],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x17,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x10,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x15,
                tile_type: TileType::ConveyR,
            },
            LevelInfo {
                attr: 0x35,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x06,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x17,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x14,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 4,
        item: [281, 298, 308, 312, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 50: Tool Shed
    LevelData {
        title: "Tool Shed",
        map: [52, 48, 0, 57],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 0, 0, 0, 5, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 0, 0, 0, 0, 0, 4, 0, 0, 4, 0, 0, 0, 0, 4, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 4, 0, 4, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0,
            0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 4, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 2, 2, 2, 2, 2, 2,
            2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            [24, 24, 24, 24, 24, 155, 127, 59],
            [224, 170, 0, 102, 102, 102, 102, 102],
            [85, 170, 68, 34, 85, 170, 68, 34],
            [90, 255, 34, 68, 34, 64, 0, 0],
            [3, 3, 12, 12, 48, 48, 192, 192],
            [4, 4, 4, 136, 80, 32, 16, 8],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::ConveyR,
            },
            LevelInfo {
                attr: 0x36,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x05,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x06,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 1,
        item: [455, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 51: Back Stairway
    LevelData {
        title: "Back Stairway",
        map: [53, 25, 48, 52],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 4, 4, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 4,
            4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 5, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 0, 0,
            0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 4, 4, 4, 4, 4, 4, 5, 0, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 5, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            [21, 241, 143, 168, 138, 248, 31, 21],
            [255, 68, 68, 255, 17, 17, 255, 0],
            [3, 1, 12, 4, 48, 16, 192, 64],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x36,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x03,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 52: Back Door
    LevelData {
        title: "Back Door",
        map: [54, 51, 50, 0],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3,
            3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 3, 3, 3, 3, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 3, 3, 3, 3, 3, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 3, 3, 3, 3,
            3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 3, 3, 3,
            3, 3, 3, 3, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            [240, 240, 240, 240, 102, 102, 0, 0],
            [105, 210, 165, 75, 150, 45, 90, 180],
            [255, 255, 255, 170, 85, 170, 85, 0],
            [3, 3, 13, 15, 54, 61, 218, 244],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x42,
                tile_type: TileType::ConveyR,
            },
            LevelInfo {
                attr: 0x46,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x03,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 53: West Wing
    LevelData {
        title: "West Wing",
        map: [55, 31, 51, 54],
        data: [
            0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 5, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 5, 0, 0, 4, 4, 4, 4, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 0, 0, 0, 0, 0, 5, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5,
            3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 5, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 5, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            [172, 174, 1, 173, 173, 2, 172, 232],
            [249, 255, 63, 213, 170, 21, 74, 132],
            [3, 3, 12, 12, 48, 48, 192, 192],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x47,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x01,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 54: West Bedroom
    LevelData {
        title: "West Bedroom",
        map: [56, 53, 52, 0],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 3, 3, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 4, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 4, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0,
            4, 0, 0, 0, 0, 0, 2, 2, 2, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 3,
            3, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 3, 3, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 4, 0, 0, 3, 3, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        gfx: [
            GFX_SPACE,
            GFX_SPACE,
            [165, 255, 189, 170, 85, 186, 69, 131],
            [168, 85, 168, 86, 207, 46, 38, 193],
            [170, 85, 130, 65, 130, 65, 130, 65],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x02,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x15,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x06,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 0,
        item: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 55: West Wing Roof
    LevelData {
        title: "West Wing Roof",
        map: [0, 37, 53, 56],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 4, 3, 3, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0,
            0, 6, 0, 0, 0, 6, 0, 0, 0, 0, 6, 0, 0, 0, 6, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 3,
            3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 0, 0,
            0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 4, 4, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 4, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 4, 0, 3, 3, 4, 4, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 5, 0, 4, 4,
        ],
        gfx: [
            GFX_SPACE,
            [0, 0, 0, 10, 13, 60, 242, 192],
            GFX_SPACE,
            [225, 132, 30, 72, 225, 132, 30, 72],
            [255, 170, 255, 164, 164, 167, 228, 60],
            [3, 0, 12, 0, 48, 0, 192, 0],
            [24, 60, 126, 255, 175, 85, 58, 16],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x45,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x03,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x06,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 4,
        item: [326, 379, 435, 457, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 56: Above the West Bedroom
    LevelData {
        title: "Above the West Bedroom",
        map: [0, 55, 54, 0],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 4, 4, 4, 4, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 0, 0, 4, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 0, 0, 0, 4, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 5, 6,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0,
            0, 0, 0, 3, 3, 0, 0, 4, 4, 4, 4, 4, 4, 4, 4, 0, 0, 0, 0,
        ],
        gfx: [
            GFX_SPACE,
            [8, 16, 32, 33, 18, 172, 64, 32],
            GFX_SPACE,
            [170, 85, 170, 85, 170, 85, 170, 85],
            [247, 170, 85, 239, 0, 0, 0, 0],
            [1, 0, 6, 9, 19, 6, 108, 152],
            [48, 96, 192, 128, 0, 0, 0, 0],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x43,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x06,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 1,
        item: [311, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 57: The Beach
    LevelData {
        title: "The Beach",
        map: [0, 50, 0, 58],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3,
            3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3,
            3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 5, 4, 4, 6, 4, 4, 4, 4, 6, 4, 4,
            4, 4, 6, 4, 4, 6, 4, 4, 3, 3, 3, 3, 3, 3, 3, 3, 2, 2, 2, 2, 2, 4, 4, 4, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 3, 3, 3, 3, 3, 3, 3, 3,
        ],
        gfx: [
            GFX_SPACE,
            [4, 5, 11, 11, 23, 55, 111, 239],
            [78, 170, 0, 64, 64, 68, 170, 255],
            [68, 0, 146, 36, 128, 40, 130, 80],
            [0, 0, 64, 4, 0, 16, 0, 1],
            [1, 3, 7, 15, 30, 55, 127, 251],
            [66, 129, 231, 129, 90, 126, 60, 66],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x17,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x10,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x54,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x52,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x62,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x16,
                tile_type: TileType::RampR,
            },
            LevelInfo {
                attr: 0x60,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 2,
        item: [438, 450, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 58: The Yacht
    LevelData {
        title: "The Yacht",
        map: [0, 57, 0, 59],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 4, 4, 3, 5, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 5, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0,
            5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            3, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 3, 0, 0, 0, 0, 5, 6, 0, 0, 0, 6, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 4, 4, 4, 4, 4, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 4, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 0,
            0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            3, 3, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 3, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
            3, 3, 3, 3, 3, 3, 3, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
        ],
        gfx: [
            GFX_SPACE,
            [206, 241, 185, 213, 239, 215, 187, 255],
            [224, 170, 56, 1, 131, 199, 124, 16],
            [187, 119, 238, 221, 187, 119, 238, 221],
            [187, 221, 221, 238, 0, 0, 0, 0],
            [128, 64, 32, 16, 8, 4, 2, 1],
            [126, 191, 191, 110, 44, 44, 173, 255],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x15,
                tile_type: TileType::ConveyL,
            },
            LevelInfo {
                attr: 0x75,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x06,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampL,
            },
            LevelInfo {
                attr: 0x02,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 1,
        item: [461, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
    // Level 59: The Bow
    LevelData {
        title: "The Bow",
        map: [0, 58, 0, 0],
        data: [
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 4, 4, 4, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 4, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
            4, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6,
            6, 6, 6, 6, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
        ],
        gfx: [
            GFX_SPACE,
            [72, 57, 38, 218, 91, 100, 156, 18],
            [255, 170, 170, 0, 170, 255, 0, 0],
            [201, 201, 201, 201, 201, 201, 201, 201],
            [255, 170, 85, 255, 0, 0, 0, 0],
            [128, 64, 32, 16, 8, 4, 2, 1],
            [64, 130, 82, 0, 0, 0, 0, 0],
            GFX_SPACE,
            GFX_SPACE,
            GFX_SPACE,
        ],
        info: [
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Item,
            },
            LevelInfo {
                attr: 0x16,
                tile_type: TileType::ConveyR,
            },
            LevelInfo {
                attr: 0x75,
                tile_type: TileType::Solid,
            },
            LevelInfo {
                attr: 0x04,
                tile_type: TileType::Floor,
            },
            LevelInfo {
                attr: 0x07,
                tile_type: TileType::RampL,
            },
            LevelInfo {
                attr: 0x17,
                tile_type: TileType::Harm,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
            LevelInfo {
                attr: 0x00,
                tile_type: TileType::Space,
            },
        ],
        item_count: 1,
        item: [282, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    },
];

// Mutable state derived from the immutable LEVEL_DATA source of truth, in
// one struct (private fields; held by Game as Box<LevelsFx> since
// OWNED-GAME-STATE Phase 7d).
pub(crate) struct LevelsFx {
    active: [LevelData; 60],
    convey_rotate: [usize; 2],
    tile: [Tile; LEVEL_TILES],
}

impl LevelsFx {
    pub(crate) fn new() -> Self {
        Self {
            active: LEVEL_DATA,
            convey_rotate: [0; 2],
            tile: [const {
                Tile {
                    tile_type: TileType::Space,
                    gfx: [0u8; 8],
                    paper: [0; 3],
                    ink: [0; 3],
                    draw_mode: DrawMode::Tile,
                }
            }; LEVEL_TILES],
        }
    }
}

impl LevelsFx {
    // C: Level_SetBorder
    pub(crate) fn set_border(&mut self, video: &mut Video) {
        let ink0 = self.tile[0].ink[0];
        video.set_border(ink0);
        self.tile[0].ink[0] = (ink0 + 3) & 0xf;
    }

    // C: Level_RestoreItems
    pub(crate) fn restore_items(&mut self) {
        let active = &mut self.active;
        *active = LEVEL_DATA;
        for level in active.iter_mut() {
            for &item in level.item.iter().take(level.item_count) {
                let item_pos = usize::try_from(item).expect("item pos >= 0");
                level.data[item_pos] = 1;
            }
        }
    }

    // C: Level_EraseItem
    pub(crate) fn erase_item(&mut self, level: RoomId, tile: i32) {
        let tile = usize::try_from(tile).expect("item tile is non-negative");
        let level_idx = level.index();
        self.active[level_idx].data[tile] = 0;
        let attr = self.active[level_idx].info[0].attr;
        let t = &mut self.tile[tile];
        t.tile_type = TileType::Space;
        t.gfx = GFX_SPACE;
        t.paper[0] = u8::try_from(attr >> 4).expect("attr high nibble fits u8");
        t.ink[0] = (attr & 15) as u8;
        t.draw_mode = DrawMode::Tile;
    }

    // Tile-domain boundary: game logic works in i32 because tiles can be
    // transiently negative mid-jump (ceiling probes). Out-of-domain reads
    // are Space by stated design - the same result the old `as usize` wrap
    // produced by landing on the >= LEVEL_TILES guard - and the single
    // checked conversion happens here, after the guard.
    // C: Level_GetTileRamp
    pub(crate) fn tile_ramp(&self, tile: i32) -> TileType {
        if tile < 0 || tile >= i32::try_from(LEVEL_TILES).expect("LEVEL_TILES = 512 fits i32") {
            return TileType::Space;
        }
        let tile = usize::try_from(tile).expect("guarded to 0..512");
        tile_type_ramp_for(self.tile[tile].tile_type)
    }

    // C: Level_GetTileType
    pub(crate) fn tile_type(&self, tile: i32, air: i32, jump: i32) -> TileType {
        if tile < 0 || tile >= i32::try_from(LEVEL_TILES).expect("LEVEL_TILES = 512 fits i32") {
            return TileType::Space;
        }
        let tile = usize::try_from(tile).expect("guarded to 0..512");
        let raw = self.tile[tile].tile_type;
        tile_type_for(raw, air, jump)
    }

    // C: LevelTicker
    pub(crate) fn ticker(&mut self) {
        let (left_offset, right_offset) = (self.convey_rotate[0], self.convey_rotate[1]);
        for t in self.tile.iter_mut() {
            match t.tile_type {
                TileType::ConveyL | TileType::RampLC => {
                    t.gfx[left_offset] = t.gfx[left_offset].rotate_right(2);
                }
                TileType::ConveyR | TileType::RampRC => {
                    // Reads gfx[left_offset] but writes gfx[right_offset] -
                    // faithful to the C original's LevelTicker; the goldens pin
                    // this. Do not symmetrise.
                    t.gfx[right_offset] = t.gfx[left_offset].rotate_left(2);
                }
                _ => {}
            }
        }
    }

    // C: Level_Drawer
    pub(crate) fn drawer(&mut self, video: &mut Video, flash: bool) {
        for (cell, t) in self.tile.iter_mut().enumerate() {
            match t.draw_mode {
                DrawMode::Tile => do_tile(video, cell, t),
                DrawMode::Item => {
                    do_item(t);
                    do_tile(video, cell, t);
                }
                DrawMode::Flash => {
                    do_flash(t, flash);
                    do_tile(video, cell, t);
                }
            }
        }
    }

    // C: Level_Init. c"" literals forbid the interior nul bytes these
    // control strings carry.
    pub(crate) fn init(&mut self, video: &mut Video, level: RoomId) {
        let level_idx = level.index();

        // Bind the fields directly: they are disjoint fields of a plain
        // struct, so the borrow checker sees that already.
        let LevelsFx {
            active,
            tile,
            convey_rotate,
        } = self;
        let level = &active[level_idx];

        let mut item: u8 = 0;
        for (cell, t) in tile.iter_mut().enumerate() {
            let last_data = usize::try_from(level.data[cell]).expect("tile index 0..=9");
            let info = &level.info[last_data];

            t.tile_type = info.tile_type;
            t.gfx = level.gfx[last_data];
            t.paper[0] = ((info.attr >> 4) & 0xf) as u8;
            t.ink[0] = (info.attr & 0xf) as u8;
            t.draw_mode = DrawMode::Tile;
            if t.tile_type == TileType::Item {
                t.ink[0] = (item & 3) + 3;
                item += 1;
                t.draw_mode = DrawMode::Item;
            } else if info.attr & 0x100 != 0 {
                t.paper[1] = t.ink[0];
                t.ink[1] = t.paper[0];
                t.draw_mode = DrawMode::Flash;
            }
            t.paper[2] = t.paper[0];
            t.ink[2] = t.ink[0];
        }

        // Find conveyor direction from info array directly
        let conv_dir = level
            .info
            .iter()
            .position(|i| i.tile_type == TileType::ConveyL);
        let dir: usize = if conv_dir.is_some() { 0 } else { 2 };

        // convey_rotate originally stored byte offsets into gfx[2]. Now stores tile indices
        convey_rotate[0] = dir;
        convey_rotate[1] = 2 - dir;

        video.pixel_fill(129 * WIDTH, 8 * WIDTH);

        // Set paper=0, ink=6. The interior nul is the \x01 control code's argument,
        // not a terminator; video write skips control+argument pairs (as does the C original).
        video.write(0, b"\x01\x00\x02\x06\x00");

        let title = std::ffi::CString::new(level.title).expect("level title has no interior NUL");
        let title_width = video_text_width(title.as_bytes_with_nul());
        video.write(
            (16 * 8 + 1) * WIDTH + (WIDTH - title_width) / 2,
            title.as_bytes_with_nul(),
        );
    }
}

static GFX_SPACE: [u8; 8] = [0u8; 8];

#[derive(Clone, Copy)]
pub(crate) enum DrawMode {
    Tile,
    Item,
    Flash,
}

struct Tile {
    pub(crate) tile_type: TileType,
    pub(crate) gfx: [u8; 8],
    pub(crate) paper: [u8; 3],
    pub(crate) ink: [u8; 3],
    pub(crate) draw_mode: DrawMode,
}

pub(crate) fn level_dir(level: RoomId, dir: Direction) -> i32 {
    LEVEL_DATA[level.index()].map[dir as usize]
}

pub(crate) fn level_item_count() -> i32 {
    let total: usize = LEVEL_DATA.iter().map(|l| l.item_count).sum();
    i32::try_from(total).expect("total item count fits i32")
}

fn do_tile(video: &mut Video, cell: usize, tile: &Tile) {
    video.draw_tile(
        i32::try_from(cell).expect("tile cell < 512"),
        tile.gfx,
        tile.paper[2],
        tile.ink[2],
    );
}

fn do_item(tile: &mut Tile) {
    tile.ink[2] = ((tile.ink[2] - 2) & 3) + 3;
}

fn do_flash(tile: &mut Tile, flash: bool) {
    tile.paper[2] = tile.paper[usize::from(flash)];
    tile.ink[2] = tile.ink[usize::from(flash)];
}

// Pure mapping cores of level_get_tile_type / level_get_tile_ramp.
pub(crate) fn tile_type_for(raw: TileType, air: i32, jump: i32) -> TileType {
    match raw {
        TileType::RampLC => TileType::ConveyR,
        TileType::RampRC => TileType::ConveyL,
        TileType::SolidFloor => {
            if air == 1 && jump == 0 {
                TileType::Solid
            } else {
                TileType::Floor
            }
        }
        t => t,
    }
}

pub(crate) fn tile_type_ramp_for(raw: TileType) -> TileType {
    match raw {
        TileType::RampLC => TileType::RampL,
        TileType::RampRC => TileType::RampR,
        t => t,
    }
}

// Tile-domain boundary: game logic works in i32 because tiles can be
// transiently negative mid-jump (ceiling probes). Out-of-domain reads are
// Space by stated design — the same result the old `as usize` wrap produced
// by landing on the >= LEVEL_TILES guard — and the single checked
// conversion happens here, after the guard.
#[cfg(test)]
mod tests {
    use super::*;

    // ---- level! const parsers ----------------------------------------------------

    const EMPTY_ROW: &str = "................................"; // 4 x 8 cells

    #[test]
    fn parse_grid_maps_glyphs_to_tile_slots() {
        let mut rows = [EMPTY_ROW; 16];
        rows[3] = concat!(".......", "5", "........................"); // 7+1+24 cells
        rows[7] = concat!("1", "..............................", "9"); // 1+30+1 cells

        let grid = parse_grid(rows);

        assert_eq!(grid.iter().filter(|&&v| v != 0).count(), 3);
        assert_eq!(grid[3 * LEVEL_W + 7], 5);
        assert_eq!(grid[7 * LEVEL_W], 1);
        assert_eq!(grid[7 * LEVEL_W + 31], 9);
        assert_eq!(grid[0], 0);
    }

    #[test]
    #[should_panic(expected = "32 cells")]
    fn parse_grid_rejects_a_short_row() {
        let mut rows = [EMPTY_ROW; 16];
        rows[0] = concat!("........", "........", "........", "......."); // 31 cells
        parse_grid(rows);
    }

    #[test]
    #[should_panic(expected = "glyph")]
    fn parse_grid_rejects_unknown_glyphs() {
        let mut rows = [EMPTY_ROW; 16];
        rows[15] = concat!("......", "x", "........................."); // 6+1+25 cells
        parse_grid(rows);
    }

    #[test]
    fn item_helpers_count_and_pad() {
        assert_eq!(item_count_of(&[439]), 1);
        assert_eq!(item_count_of(&[]), 0);
        assert_eq!(
            item_positions(&[439]),
            [439, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        );
    }

    #[test]
    fn solid_floor_is_solid_only_at_jump_start() {
        assert_eq!(tile_type_for(TileType::SolidFloor, 1, 0), TileType::Solid);
        assert_eq!(tile_type_for(TileType::SolidFloor, 1, 1), TileType::Floor);
        assert_eq!(tile_type_for(TileType::SolidFloor, 0, 0), TileType::Floor);
        assert_eq!(tile_type_for(TileType::SolidFloor, 2, 0), TileType::Floor);
    }

    #[test]
    fn ramp_conveyor_mappings() {
        assert_eq!(tile_type_for(TileType::RampLC, 0, 0), TileType::ConveyR);
        assert_eq!(tile_type_for(TileType::RampRC, 0, 0), TileType::ConveyL);
        assert_eq!(tile_type_ramp_for(TileType::RampLC), TileType::RampL);
        assert_eq!(tile_type_ramp_for(TileType::RampRC), TileType::RampR);
    }

    #[test]
    fn all_other_types_map_to_themselves() {
        const OTHERS: [TileType; 9] = [
            TileType::Item,
            TileType::Space,
            TileType::Solid,
            TileType::Floor,
            TileType::ConveyL,
            TileType::ConveyR,
            TileType::RampL,
            TileType::RampR,
            TileType::Harm,
        ];
        for t in OTHERS {
            assert_eq!(tile_type_for(t, 1, 0), t);
            assert_eq!(tile_type_ramp_for(t), t);
        }
    }
}
