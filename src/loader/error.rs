use std::fmt;

/// An error constructing an extension registration set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError {
    /// A canonical name or an optional-prefix name is registered more than once.
    DuplicateName { name: String },
    /// A required extension identity was not registered before its requester.
    MissingRequiredExtension {
        extension_id: &'static str,
        required_extension_id: &'static str,
    },
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateName { name } => {
                write!(f, "module name `{name}` is registered more than once")
            }
            Self::MissingRequiredExtension {
                extension_id,
                required_extension_id,
            } => write!(
                f,
                "extension `{extension_id}` requires extension `{required_extension_id}` to be registered earlier"
            ),
        }
    }
}

impl std::error::Error for BuildError {}
