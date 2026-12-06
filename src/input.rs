use crate::number::Number;

/// One value a host supplies for a technical variable.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum InputValue {
    /// Text exactly as before; the engine parses a decimal from it.
    Text(String),
    /// A number only; the engine parses no text for it.
    Number(Number),
    /// Both, supplied by the host; the engine parses nothing.
    Both { text: String, number: Number },
}

/// How the conditions of active rules read one technical variable.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Usage {
    /// An active condition reads the variable as text.
    pub text: bool,
    /// An active condition reads the variable as a number.
    pub number: bool,
}

impl Usage {
    pub(crate) const NONE: Self = Self {
        text: false,
        number: false,
    };

    pub(crate) const fn merge(self, other: Self) -> Self {
        Self {
            text: self.text || other.text,
            number: self.number || other.number,
        }
    }
}
