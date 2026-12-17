//! Shared pixel art for painted road cells and the scenario brush previews.
use ca_core::disruptions::Disruption;

pub const DISRUPTION_ART_SIZE: usize = 36;
const SIDE: usize = DISRUPTION_ART_SIZE;
const ART_BYTES: usize = SIDE * SIDE * 4;
const SPRITE_SIDE: usize = 12;
const SPRITE_MARGIN: usize = (SIDE - SPRITE_SIDE * 2) / 2;

pub(crate) static ATLAS: [[u8; ART_BYTES]; 6] = make_atlas();

pub fn disruption_art(mark: Disruption) -> &'static [u8] {
    &ATLAS[mark as usize - 1]
}

const fn make_atlas() -> [[u8; ART_BYTES]; 6] {
    use Disruption::{Cone, Flood, LaneBlock, Pothole, Tree, Worker};
    let marks = [LaneBlock, Flood, Pothole, Worker, Tree, Cone];
    let mut atlas = [[0; ART_BYTES]; 6];
    let mut index = 0;
    while index < marks.len() {
        let mark = marks[index];
        atlas[mark as usize - 1] = rasterize(mark, &SPRITES[index]);
        index += 1;
    }
    atlas
}

const fn rasterize(
    mark: Disruption,
    sprite: &[&[u8; SPRITE_SIDE]; SPRITE_SIDE],
) -> [u8; ART_BYTES] {
    let mut image = [0; ART_BYTES];
    let mut y = 0;
    while y < SIDE {
        let mut x = 0;
        while x < SIDE {
            let code = if x >= SPRITE_MARGIN
                && x < SIDE - SPRITE_MARGIN
                && y >= SPRITE_MARGIN
                && y < SIDE - SPRITE_MARGIN
            {
                sprite[(y - SPRITE_MARGIN) / 2][(x - SPRITE_MARGIN) / 2]
            } else {
                b'.'
            };
            let color = if code == b'.' {
                pavement(mark, x * 24 / SIDE, y * 24 / SIDE)
            } else {
                sprite_color(mark, code)
            };
            let start = (y * SIDE + x) * 4;
            image[start] = color[0];
            image[start + 1] = color[1];
            image[start + 2] = color[2];
            image[start + 3] = color[3];
            x += 1;
        }
        y += 1;
    }
    image
}

const fn pavement(mark: Disruption, x: usize, y: usize) -> [u8; 4] {
    match mark {
        Disruption::Flood => [53, 73, 86, 255],
        Disruption::Pothole => {
            // Stepped Inlay patch, in the prototype's 24-unit coordinates.
            let (left, right) = match y {
                4..6 => (8, 16),
                6..8 => (5, 20),
                8 => (2, 20),
                9..15 => (2, 22),
                15 => (2, 20),
                16..18 => (4, 20),
                18..20 => (7, 16),
                _ => (0, 0),
            };
            let alpha = match (x, y) {
                (2..=3, 8..=9) | (5..=6, 5..=6) | (18..=20, 18..=19) | (21..=22, 14..=15) => 166,
                _ if x >= left && x < right => 66,
                _ => 0,
            };
            [185, 166, 135, alpha]
        }
        _ => [0; 4],
    }
}

const fn sprite_color(mark: Disruption, code: u8) -> [u8; 4] {
    match code {
        b'a' => match mark {
            Disruption::LaneBlock => [219, 148, 104, 255],
            Disruption::Flood => [143, 191, 216, 255],
            Disruption::Pothole => [185, 166, 135, 255],
            Disruption::Worker => [236, 194, 105, 255],
            Disruption::Tree => [145, 183, 135, 255],
            Disruption::Cone => [237, 162, 108, 255],
        },
        b'x' => [24, 28, 28, 255],
        b'h' => [248, 222, 177, 255],
        b'b' => [74, 129, 159, 255],
        b'g' => [73, 107, 67, 255],
        b't' => [141, 96, 69, 255],
        b's' => [116, 97, 76, 255],
        b'v' => [72, 98, 118, 255],
        b'w' => [255, 241, 211, 255],
        _ => panic!("unknown disruption sprite color"),
    }
}

// Lane block, flood, pothole, worker, fallen tree, cone. A dot leaves the pavement visible.
const SPRITES: [[&[u8; SPRITE_SIDE]; SPRITE_SIDE]; 6] = [
    [
        b"............",
        b"............",
        b"xxxxxxxxxxxx",
        b"xaahxaaahxax",
        b"xahxaaahxaax",
        b"xhxaaahxaaax",
        b"xxxxxxxxxxxx",
        b".xax....xax.",
        b".xax....xax.",
        b".xxx....xxx.",
        b"............",
        b"............",
    ],
    [
        b"............",
        b"............",
        b"..bb....bb..",
        b".baa.bb.baab",
        b"bb.baba.b.bb",
        b"bbbbbbbbbbbb",
        b"..bb....bb..",
        b".baa.bb.baab",
        b"bb.baba.b.bb",
        b"bbbbbbbbbbbb",
        b"............",
        b"............",
    ],
    [
        b"............",
        b"............",
        b"....aaa.....",
        b"..aaaxxaaa..",
        b".aaxxxxxxxa.",
        b"aaxxxxxxxsaa",
        b"axxxxxxxssxa",
        b".asxssssxxa.",
        b"..aasxxaaa..",
        b"....aaa.....",
        b"............",
        b"............",
    ],
    [
        b".....xx.....",
        b"....xaax....",
        b"...xaahax...",
        b"...xxxxxx...",
        b"....xhhx....",
        b"...xaaaax...",
        b"..xahhhaax..",
        b"..xahhhaax..",
        b"...xvvvvx...",
        b"...xvxxvx...",
        b"...xvxxvx...",
        b"...xxxxxx...",
    ],
    [
        b"............",
        b"..aa........",
        b".aaaga......",
        b"aaaaaga.....",
        b"aagaaggg..t.",
        b".gaggttt.ttt",
        b".gggag.ttth.",
        b"..ggg...ttht",
        b".........tt.",
        b".........t.t",
        b"............",
        b"............",
    ],
    [
        b"............",
        b".....xx.....",
        b"....xaax....",
        b"....xaax....",
        b"....xwwx....",
        b"...xwwwwx...",
        b"...xaaaax...",
        b"..xaaaaaax..",
        b"..xaataaax..",
        b".xaaaaaaatx.",
        b".xxxxxxxxxx.",
        b"............",
    ],
];
