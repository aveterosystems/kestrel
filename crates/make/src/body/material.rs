//! What a solid is made of, as far as it can be seen.

use ecad_render::three::solid::colour;
use ecad_step::Colour;

/// A material by its colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Material {
    #[default]
    Black,
    Grey,
    White,
    Beige,
    Brown,
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    /// Tinned or plain metal.
    Metal,
    Gold,
    Copper,
    /// Glass and clear plastic.
    Clear,
}

impl Material {
    pub const ALL: [Self; 14] = [
        Self::Black,
        Self::Grey,
        Self::White,
        Self::Beige,
        Self::Brown,
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Blue,
        Self::Metal,
        Self::Gold,
        Self::Copper,
        Self::Clear,
    ];

    /// Its word in the lines of a description.
    pub fn name(self) -> &'static str {
        match self {
            Self::Black => "black",
            Self::Grey => "grey",
            Self::White => "white",
            Self::Beige => "beige",
            Self::Brown => "brown",
            Self::Red => "red",
            Self::Orange => "orange",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Blue => "blue",
            Self::Metal => "metal",
            Self::Gold => "gold",
            Self::Copper => "copper",
            Self::Clear => "clear",
        }
    }

    pub fn of_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|material| material.name() == name)
    }

    /// Those of the generic models where they have it, so that made models look like them.
    pub fn colour(self) -> Colour {
        match self {
            Self::Black => colour::BODY,
            Self::Grey => colour::GREY,
            Self::White => colour::WHITE,
            Self::Beige => colour::CERAMIC,
            Self::Brown => [0.33, 0.2, 0.13, 1.0],
            Self::Red => [0.65, 0.12, 0.1, 1.0],
            Self::Orange => colour::ORANGE,
            Self::Yellow => colour::TAPE,
            Self::Green => colour::GREEN,
            Self::Blue => [0.12, 0.27, 0.55, 1.0],
            Self::Metal => colour::TIN,
            Self::Gold => colour::GOLD,
            Self::Copper => colour::COPPER,
            Self::Clear => colour::GLASS,
        }
    }

    /// The material that comes closest to a colour.
    pub fn near(colour: Colour) -> Self {
        let far = |material: &Self| {
            let of = material.colour();
            let sum: f32 = (0..4).map(|i| (of[i] - colour[i]).powi(2)).sum();
            sum
        };
        let mut all = Self::ALL.into_iter();
        let first = all.next().unwrap_or_default();
        all.fold(first, |best, one| if far(&one) < far(&best) { one } else { best })
    }

    /// Whether a pin can be of it.
    pub fn is_metal(self) -> bool {
        matches!(self, Self::Metal | Self::Gold | Self::Copper)
    }
}
