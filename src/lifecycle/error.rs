use std::fmt;

/// Installation or cleanup failure. Multiple failures preserve lifecycle order.
#[derive(Debug)]
pub enum LifecycleError {
    WrongRuntime,
    ContextAlreadyInitialized,
    ContextNotInitialized,
    Closed,
    Closing,
    Lifecycle {
        extension_id: &'static str,
        operation: &'static str,
        source: rquickjs::Error,
    },
    Job(rquickjs::JobError),
    Multiple(Vec<LifecycleError>),
}

impl fmt::Display for LifecycleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongRuntime => f.write_str("context belongs to another runtime"),
            Self::ContextAlreadyInitialized => {
                f.write_str("context initialization was already attempted")
            }
            Self::ContextNotInitialized => {
                f.write_str("context is not tracked by this installation")
            }
            Self::Closed => f.write_str("installation is closed"),
            Self::Closing => f.write_str("installation cleanup is incomplete"),
            Self::Lifecycle {
                extension_id,
                operation,
                source,
            } => write!(f, "extension {extension_id:?} {operation} failed: {source}"),
            Self::Job(error) => write!(f, "runtime job failed during lifecycle operation: {error}"),
            Self::Multiple(errors) => {
                write!(f, "{} installation errors", errors.len())?;
                for error in errors {
                    write!(f, "; {error}")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for LifecycleError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Lifecycle { source, .. } => Some(source),
            Self::Job(error) => Some(error),
            Self::Multiple(errors) => errors.first().map(|error| error as &dyn std::error::Error),
            _ => None,
        }
    }
}
