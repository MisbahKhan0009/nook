//! The Tycoon board: 32 squares round a 9×9 ring, colour groups, rents and the luck cards.
//! Every name and card text here is original.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Start,
    /// A street: colour group, price, rent with no houses, price of one house.
    Prop {
        group: u8,
        price: i32,
        base: i32,
        house: i32,
    },
    Depot,
    Utility,
    Tax(i32),
    Luck,
    Lockup,
    Rest,
    Arrest,
}

#[derive(Clone, Copy, Debug)]
pub struct Sq {
    /// At most 6 characters: it has to fit a board cell.
    pub name: &'static str,
    pub kind: Kind,
}

const fn prop(name: &'static str, group: u8, price: i32, base: i32, house: i32) -> Sq {
    Sq { name, kind: Kind::Prop { group, price, base, house } }
}

const fn sq(name: &'static str, kind: Kind) -> Sq {
    Sq { name, kind }
}

pub const SQUARES: [Sq; 32] = [
    sq("Start", Kind::Start),
    prop("Moss", 0, 60, 2, 50),
    sq("Luck", Kind::Luck),
    prop("Fern", 0, 60, 4, 50),
    sq("Levy", Kind::Tax(100)),
    sq("Rail N", Kind::Depot),
    prop("Pine", 1, 100, 6, 50),
    prop("Cedar", 1, 100, 6, 50),
    sq("Lockup", Kind::Lockup),
    prop("Elm", 1, 120, 8, 50),
    sq("Power", Kind::Utility),
    prop("Clay", 2, 140, 10, 100),
    prop("Brick", 2, 140, 10, 100),
    sq("Rail E", Kind::Depot),
    prop("Slate", 2, 160, 12, 100),
    sq("Luck", Kind::Luck),
    sq("Rest", Kind::Rest),
    prop("Reed", 3, 180, 14, 100),
    prop("Fig", 3, 180, 14, 100),
    sq("Luck", Kind::Luck),
    prop("Oak", 3, 200, 16, 100),
    sq("Rail S", Kind::Depot),
    prop("Harbor", 4, 220, 18, 150),
    prop("Quay", 4, 220, 18, 150),
    sq("Arrest", Kind::Arrest),
    sq("Water", Kind::Utility),
    prop("Pier", 4, 240, 20, 150),
    sq("Rail W", Kind::Depot),
    sq("Duty", Kind::Tax(75)),
    prop("Summit", 5, 350, 35, 200),
    sq("Luck", Kind::Luck),
    prop("Crest", 5, 400, 50, 200),
];

pub const SQUARE_COUNT: usize = 32;
pub const LOCKUP: u8 = 8;
pub const START_CASH: i32 = 1500;
pub const PASS_START: i32 = 200;
pub const JAIL_FINE: i32 = 50;
/// Rent multipliers of `base` for 0..=5 houses (5 is a hotel).
pub const RENT_STEPS: [i32; 6] = [1, 5, 15, 45, 80, 125];
pub const MAX_HOUSES: u8 = 5;

/// What a player owns of a kind can be priced from the square alone.
pub fn price(i: usize) -> i32 {
    match SQUARES[i].kind {
        Kind::Prop { price, .. } => price,
        Kind::Depot => 200,
        Kind::Utility => 150,
        _ => 0,
    }
}

pub fn buyable(i: usize) -> bool {
    price(i) > 0
}

/// Squares of colour group `g`.
pub fn group_squares(g: u8) -> Vec<usize> {
    (0..SQUARE_COUNT)
        .filter(|&i| matches!(SQUARES[i].kind, Kind::Prop { group, .. } if group == g))
        .collect()
}

pub fn group_of(i: usize) -> Option<u8> {
    match SQUARES[i].kind {
        Kind::Prop { group, .. } => Some(group),
        _ => None,
    }
}

/// Cell (column, row) of square `i` on the 9×9 ring: Start bottom right, clockwise.
pub fn ring_xy(i: usize) -> (u16, u16) {
    let i = i as u16;
    match i {
        0..=8 => (8 - i, 8),
        9..=16 => (0, 16 - i),
        17..=24 => (i - 16, 0),
        _ => (8, i - 24),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Card {
    Gain(i32),
    Pay(i32),
    /// Collect (positive) or pay (negative) this from every other player.
    EachOther(i32),
    GoStart,
    Forward(u8),
    Back(u8),
    NearestDepot,
    Arrest,
}

pub const CARD_COUNT: usize = 12;
pub const CARDS: [(Card, &str); CARD_COUNT] = [
    (Card::Gain(50), "found a rare coin, collect 50"),
    (Card::Pay(60), "roof leak, pay 60"),
    (Card::GoStart, "advance to Start"),
    (Card::EachOther(25), "birthday, collect 25 from each"),
    (Card::Pay(30), "speeding fine, pay 30"),
    (Card::Arrest, "caught napping, go to the lockup"),
    (Card::Forward(3), "tailwind, advance 3"),
    (Card::Back(3), "detour, go back 3"),
    (Card::Gain(80), "tax refund, collect 80"),
    (Card::NearestDepot, "advance to the nearest rail stop"),
    (Card::EachOther(-25), "round of drinks, pay 25 to each"),
    (Card::Gain(100), "prize draw, collect 100"),
];
