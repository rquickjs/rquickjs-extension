#[cfg(feature = "futures")]
pub(crate) use self::r#async::AsyncRegistration;
pub(crate) use self::sync::SyncRegistration;

#[cfg(feature = "futures")]
mod r#async;
mod sync;

#[cfg(feature = "futures")]
use std::{future::Future, pin::Pin};

#[cfg(feature = "futures")]
pub(crate) type LifecycleFuture<'a> = Pin<Box<dyn Future<Output = rquickjs::Result<()>> + 'a>>;
