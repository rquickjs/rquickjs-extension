use std::fmt;

/// An error constructing an extension registration set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError {
    /// A canonical name or an optional-prefix name is registered more than once.
    DuplicateName { name: String },
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateName { name } => {
                write!(f, "module name `{name}` is registered more than once")
            }
        }
    }
}

impl std::error::Error for BuildError {}
