//! Explicit, runtime-bound extension installation and cleanup.
//!
//! Owners require explicit shutdown. Dropping only drops ordinary Rust state;
//! it does not run lifecycle callbacks. Extensions manage their own runtime hooks.

use crate::Extension;
use rquickjs::{Ctx, Result, Runtime};

#[cfg(feature = "futures")]
use crate::AsyncExtension;
#[cfg(feature = "futures")]
use rquickjs::AsyncRuntime;
#[cfg(feature = "futures")]
use std::{future::Future, pin::Pin};

#[cfg(feature = "futures")]
type LifecycleFuture<'a> = Pin<Box<dyn Future<Output = Result<()>> + 'a>>;

trait ErasedExtension: Send + Sync {
    fn setup(&self, runtime: &Runtime) -> Result<()>;
    fn setup_context(&self, ctx: &Ctx<'_>) -> Result<()>;
    fn shutdown_context(&self, ctx: &Ctx<'_>) -> Result<()>;
    fn shutdown(&self, runtime: &Runtime) -> Result<()>;
}

struct ExtensionState<M: Extension> {
    options: M::Options,
}

impl<M: Extension> ErasedExtension for ExtensionState<M> {
    fn setup(&self, runtime: &Runtime) -> Result<()> {
        M::setup(runtime, &self.options)
    }
    fn setup_context(&self, ctx: &Ctx<'_>) -> Result<()> {
        let options = self.options.clone();
        M::setup_context(ctx, &options)?;
        ctx.store_userdata(options)?;
        Ok(())
    }
    fn shutdown_context(&self, ctx: &Ctx<'_>) -> Result<()> {
        M::shutdown_context(ctx)
    }
    fn shutdown(&self, runtime: &Runtime) -> Result<()> {
        M::shutdown(runtime, &self.options)
    }
}

#[cfg(feature = "futures")]
trait ErasedAsyncExtension: Send + Sync {
    fn setup<'a>(&'a self, runtime: &'a AsyncRuntime) -> LifecycleFuture<'a>;
    fn setup_context<'a, 'js>(&'a self, ctx: &'a Ctx<'js>) -> LifecycleFuture<'a>;
    fn shutdown_context<'a, 'js>(&'a self, ctx: &'a Ctx<'js>) -> LifecycleFuture<'a>;
    fn shutdown<'a>(&'a self, runtime: &'a AsyncRuntime) -> LifecycleFuture<'a>;
}

#[cfg(feature = "futures")]
struct AsyncExtensionState<M: AsyncExtension> {
    options: M::Options,
}

#[cfg(feature = "futures")]
impl<M: AsyncExtension> ErasedAsyncExtension for AsyncExtensionState<M> {
    fn setup<'a>(&'a self, runtime: &'a AsyncRuntime) -> LifecycleFuture<'a> {
        Box::pin(M::setup(runtime, &self.options))
    }
    fn setup_context<'a, 'js>(&'a self, ctx: &'a Ctx<'js>) -> LifecycleFuture<'a> {
        Box::pin(async move {
            let options = self.options.clone();
            M::setup_context(ctx, &options).await?;
            ctx.store_userdata(options)?;
            Ok(())
        })
    }
    fn shutdown_context<'a, 'js>(&'a self, ctx: &'a Ctx<'js>) -> LifecycleFuture<'a> {
        Box::pin(M::shutdown_context(ctx))
    }
    fn shutdown<'a>(&'a self, runtime: &'a AsyncRuntime) -> LifecycleFuture<'a> {
        Box::pin(M::shutdown(runtime, &self.options))
    }
}

pub(crate) struct SyncRegistration {
    pub(crate) id: &'static str,
    state: Box<dyn ErasedExtension>,
}

impl SyncRegistration {
    pub(crate) fn new<M: Extension>(options: M::Options) -> Self {
        Self {
            id: M::id(),
            state: Box::new(ExtensionState::<M> { options }),
        }
    }
}

#[cfg(feature = "futures")]
pub(crate) struct AsyncRegistration {
    pub(crate) id: &'static str,
    state: Box<dyn ErasedAsyncExtension>,
}

#[cfg(feature = "futures")]
impl AsyncRegistration {
    pub(crate) fn new<M: AsyncExtension>(options: M::Options) -> Self {
        Self {
            id: M::id(),
            state: Box::new(AsyncExtensionState::<M> { options }),
        }
    }
}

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

mod error;
pub use error::LifecycleError;

mod base;
pub use base::ExtensionsLifecycle;
#[cfg(feature = "futures")]
mod r#async;
#[cfg(feature = "futures")]
pub use r#async::AsyncExtensionsLifecycle;
