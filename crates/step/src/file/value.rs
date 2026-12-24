//! One value of a record.

/// A value in a record's list.
#[derive(Clone, Debug, PartialEq)]
pub enum Value<'a> {
    Ref(u32),
    Number(f64),
    /// Between dots, such as `.T.`.
    Word(&'a [u8]),
    Text(&'a [u8]),
    List(Vec<Value<'a>>),
    /// Left out, or worked out from others.
    None,
}

impl<'a> Value<'a> {
    /// The number of the record it refers to.
    pub fn id(&self) -> Option<u32> {
        match self {
            Self::Ref(id) => Some(*id),
            _ => None,
        }
    }

    pub fn number(&self) -> Option<f64> {
        match self {
            Self::Number(n) => Some(*n),
            // A measure with its type written out, such as `LENGTH_MEASURE(1.)`.
            Self::List(l) if l.len() == 1 => l[0].number(),
            _ => None,
        }
    }

    /// What is in the list, or nothing if it is none.
    pub fn list(&self) -> &[Value<'a>] {
        match self {
            Self::List(l) => l,
            _ => &[],
        }
    }

    /// The records a list refers to.
    pub fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.list().iter().filter_map(Self::id)
    }

    pub fn is_true(&self) -> bool {
        matches!(self, Self::Word(b"T"))
    }
}
