pub use self::error::LifecycleError;
#[cfg(feature = "futures")]
pub use self::r#async::AsyncExtensionsLifecycle;
pub use self::sync::ExtensionsLifecycle;

#[cfg(feature = "futures")]
mod r#async;
mod error;
mod sync;

fn finish(mut errors: Vec<LifecycleError>) -> std::result::Result<(), LifecycleError> {
    match errors.len() {
        0 => Ok(()),
        1 => Err(errors.remove(0)),
        _ => Err(LifecycleError::Multiple(errors)),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Open,
    Closing,
    Closed,
}

impl Phase {
    fn ensure_open(self) -> std::result::Result<(), LifecycleError> {
        match self {
            Self::Open => Ok(()),
            Self::Closing => Err(LifecycleError::Closing),
            Self::Closed => Err(LifecycleError::Closed),
        }
    }
}

struct RetainedContext<C> {
    id: usize,
    context: C,
    attempted: usize,
}
