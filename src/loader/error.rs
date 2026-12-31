use std::fmt;

/// An invalid extension configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError {
    /// An import name is registered more than once.
    DuplicateName { name: String },
    /// A required extension ID is missing or registered after the extension that needs it.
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
