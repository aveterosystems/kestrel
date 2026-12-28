//! What makes a drawing worse, in steps of the grid.
//!
//! The kinds and their order are published: H. C. Purchase, "Which aesthetic has the greatest effect on human
//! understanding?" (Graph Drawing 1997), found that crossings hinder readers most and bends next, and M. Wybrow,
//! K. Marriott and P. J. Stuckey, "Orthogonal connector routing" (Graph Drawing 2009), weigh the length of a wire
//! against its bends in the same way as here. The amounts are our own choice, set by looking at drawings.

/// A corner in a wire.
pub const BEND: i32 = 4;
/// Two wires that cross without being joined.
pub const CROSSING: i32 = 26;
/// A place where a wire branches off.
pub const BRANCH: i32 = 1;
/// A step right beside another wire, which is only half as far away as two pins are.
pub const BESIDE: i32 = 1;
/// A step across the way out of a pin that is not joined yet.
pub const HELD: i32 = 2;
/// The symbol of a supply, or a label for one.
pub const SUPPLY: i32 = 8;
/// What names cost against wires.
#[derive(Clone, Copy, Debug)]
pub struct Naming {
    /// A label. A join by name takes two.
    pub label: i32,
    /// How much more a label costs on a net that is all in one drawing, where a wire does.
    pub local: i32,
    /// How much more a label costs than the symbol of a supply.
    pub supply_label: i32,
    /// The longest wire that a place is chosen for. Beyond that, a name costs about as much.
    pub worthwhile: i32,
}

impl Naming {
    /// Wires wherever a reader can follow them. A label for a supply costs more than the longest way to a symbol, so it
    /// only comes where no symbol has room at all.
    pub const SPARE: Self = Self {
        label: 32,
        local: 30,
        supply_label: 2 * REACH,
        worthwhile: 60,
    };
    /// Between many parts long wires cross and are slow to find, so names come sooner.
    pub const CROWDED: Self = Self {
        label: 18,
        local: 0,
        supply_label: 10,
        worthwhile: 36,
    };
}

/// How much more a label costs on a net that nobody named, as its name tells the reader nothing.
pub const NAMELESS: i32 = 10;
/// Text that has to be read from the side.
pub const UPRIGHT: i32 = 5;
/// The longest way anything goes for a flag.
pub const REACH: i32 = 48;
/// How much more it costs to name the net of one of KiCad's own signs, instead of putting it where the net begins.
pub const SIGN: i32 = 30;
/// How much more it costs to name the supply of a part that steadies or protects a pin, instead of hanging it there.
pub const SUPPORT: i32 = 20;
/// A name on a net that only wires may join. It's worth going round everything else instead.
pub const FORBIDDEN: i32 = 400;
