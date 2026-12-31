//! Explicit, runtime-bound extension installation and cleanup.
//!
//! Owners require explicit shutdown. Dropping only drops ordinary Rust state;
//! it does not run lifecycle callbacks. Extensions manage their own runtime hooks.

use std::fmt;

use crate::Extension;
use rquickjs::{Context, Ctx, Result, Runtime};

#[cfg(feature = "futures")]
use crate::AsyncExtension;
#[cfg(feature = "futures")]
use rquickjs::{AsyncContext, AsyncRuntime};
#[cfg(feature = "futures")]
use std::{future::Future, pin::Pin, task::Poll};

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

enum RegistrationKind {
    Sync(Box<dyn ErasedExtension>),
    #[cfg(feature = "futures")]
    Async(Box<dyn ErasedAsyncExtension>),
}

pub(crate) struct InstallationRegistration {
    pub(crate) id: &'static str,
    kind: RegistrationKind,
}

impl InstallationRegistration {
    pub(crate) fn new<M: Extension>(options: M::Options) -> Self {
        Self {
            id: M::id(),
            kind: RegistrationKind::Sync(Box::new(ExtensionState::<M> { options })),
        }
    }

    #[cfg(feature = "futures")]
    pub(crate) fn new_async<M: AsyncExtension>(options: M::Options) -> Self {
        Self {
            id: M::id(),
            kind: RegistrationKind::Async(Box::new(AsyncExtensionState::<M> { options })),
        }
    }
}

struct Entry<S> {
    id: &'static str,
    state: S,
}

type SyncEntry = Entry<Box<dyn ErasedExtension>>;
#[cfg(feature = "futures")]
type AsyncEntry = Entry<Box<dyn ErasedAsyncExtension>>;

fn sync_entries(
    registrations: Vec<InstallationRegistration>,
) -> std::result::Result<Vec<SyncEntry>, InstallationError> {
    registrations
        .into_iter()
        .map(|registration| match registration.kind {
            RegistrationKind::Sync(state) => Ok(Entry {
                id: registration.id,
                state,
            }),
            #[cfg(feature = "futures")]
            RegistrationKind::Async(_) => Err(InstallationError::AsyncRequired {
                extension_id: registration.id,
            }),
        })
        .collect()
}

#[cfg(feature = "futures")]
fn async_entries(
    registrations: Vec<InstallationRegistration>,
) -> std::result::Result<Vec<AsyncEntry>, InstallationError> {
    registrations
        .into_iter()
        .map(|registration| match registration.kind {
            RegistrationKind::Async(state) => Ok(Entry {
                id: registration.id,
                state,
            }),
            RegistrationKind::Sync(_) => Err(InstallationError::SyncRequired {
                extension_id: registration.id,
            }),
        })
        .collect()
}

/// Installation or cleanup failure. Multiple failures preserve lifecycle order.
#[derive(Debug)]
pub enum InstallationError {
    AsyncRequired {
        extension_id: &'static str,
    },
    SyncRequired {
        extension_id: &'static str,
    },
    WrongRuntime,
    ContextAlreadyInitialized,
    Closed,
    Closing,
    Lifecycle {
        extension_id: &'static str,
        operation: &'static str,
        source: rquickjs::Error,
    },
    Job(rquickjs::JobError),
    Multiple(Vec<InstallationError>),
}

impl fmt::Display for InstallationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AsyncRequired { extension_id } => {
                write!(f, "extension {extension_id:?} requires async installation")
            }
            Self::SyncRequired { extension_id } => {
                write!(f, "extension {extension_id:?} requires synchronous installation; register its AsyncExtension implementation for an async runtime")
            }
            Self::WrongRuntime => f.write_str("context belongs to another runtime"),
            Self::ContextAlreadyInitialized => {
                f.write_str("context initialization was already attempted")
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

impl std::error::Error for InstallationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Lifecycle { source, .. } => Some(source),
            Self::Job(error) => Some(error),
            Self::Multiple(errors) => errors.first().map(|error| error as &dyn std::error::Error),
            _ => None,
        }
    }
}

fn lifecycle(
    extension_id: &'static str,
    operation: &'static str,
    source: rquickjs::Error,
) -> InstallationError {
    InstallationError::Lifecycle {
        extension_id,
        operation,
        source,
    }
}

fn finish(mut errors: Vec<InstallationError>) -> std::result::Result<(), InstallationError> {
    match errors.len() {
        0 => Ok(()),
        1 => Err(errors.remove(0)),
        _ => Err(InstallationError::Multiple(errors)),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Open,
    Closing,
    Closed,
}

impl Phase {
    fn ensure_open(self) -> std::result::Result<(), InstallationError> {
        match self {
            Self::Open => Ok(()),
            Self::Closing => Err(InstallationError::Closing),
            Self::Closed => Err(InstallationError::Closed),
        }
    }
}

struct RetainedContext<C> {
    id: usize,
    context: C,
    attempted: usize,
}

/// Runtime-bound synchronous installation. Call [`Self::shutdown`] explicitly.
/// Failed context setup is retained and cannot be retried. Shutdown failure
/// retains options and contexts so another shutdown can retry cleanup.
#[must_use = "installed extensions require explicit shutdown"]
pub struct InstalledExtensions {
    runtime: Runtime,
    entries: Vec<SyncEntry>,
    contexts: Vec<RetainedContext<Context>>,
    phase: Phase,
}

impl<R, L> crate::loader::Extensions<R, L>
where
    R: rquickjs::loader::Resolver + 'static,
    L: rquickjs::loader::Loader + 'static,
{
    pub fn install(
        self,
        runtime: &Runtime,
    ) -> std::result::Result<InstalledExtensions, InstallationError> {
        let entries = sync_entries(self.registrations)?;
        for index in 0..entries.len() {
            if let Err(source) = entries[index].state.setup(runtime) {
                let mut errors = vec![lifecycle(entries[index].id, "setup", source)];
                for entry in entries[..=index].iter().rev() {
                    if let Err(source) = entry.state.shutdown(runtime) {
                        errors.push(lifecycle(entry.id, "shutdown", source));
                    }
                }
                finish(errors)?;
            }
        }
        runtime.set_loader(self.resolver, self.loader);
        Ok(InstalledExtensions {
            runtime: runtime.clone(),
            entries,
            contexts: Vec::new(),
            phase: Phase::Open,
        })
    }

    #[cfg(feature = "futures")]
    pub async fn async_install(
        self,
        runtime: &AsyncRuntime,
    ) -> std::result::Result<AsyncInstalledExtensions, InstallationError> {
        let entries = async_entries(self.registrations)?;
        for index in 0..entries.len() {
            let mut errors = Vec::new();
            if let Err(source) =
                drive_lifecycle(runtime, entries[index].state.setup(runtime), &mut errors).await
            {
                errors.insert(0, lifecycle(entries[index].id, "setup", source));
            }
            if !errors.is_empty() {
                for entry in entries[..=index].iter().rev() {
                    if let Err(source) =
                        drive_lifecycle(runtime, entry.state.shutdown(runtime), &mut errors).await
                    {
                        errors.push(lifecycle(entry.id, "shutdown", source));
                    }
                }
                finish(errors)?;
            }
        }
        runtime.set_loader(self.resolver, self.loader).await;
        Ok(AsyncInstalledExtensions {
            runtime: runtime.clone(),
            entries,
            contexts: Vec::new(),
            phase: Phase::Open,
        })
    }
}

impl InstalledExtensions {
    pub fn setup_context(
        &mut self,
        context: &Context,
    ) -> std::result::Result<(), InstallationError> {
        self.phase.ensure_open()?;
        if !self.runtime.is_same_runtime(context.runtime()) {
            return Err(InstallationError::WrongRuntime);
        }
        let id = context.as_raw().as_ptr() as usize;
        if self.contexts.iter().any(|context| context.id == id) {
            return Err(InstallationError::ContextAlreadyInitialized);
        }
        self.contexts.push(RetainedContext {
            id,
            context: context.clone(),
            attempted: 0,
        });
        let retained = self.contexts.last_mut().ok_or(InstallationError::Closed)?;
        context.with(|ctx| {
            for entry in &self.entries {
                retained.attempted += 1;
                entry
                    .state
                    .setup_context(&ctx)
                    .map_err(|source| lifecycle(entry.id, "setup_context", source))?;
            }
            Ok(())
        })
    }

    pub fn shutdown(&mut self) -> std::result::Result<(), InstallationError> {
        if self.phase == Phase::Closed {
            return Ok(());
        }
        self.phase = Phase::Closing;
        let mut errors = Vec::new();
        for retained in self.contexts.iter().rev() {
            retained.context.with(|ctx| {
                for entry in self.entries[..retained.attempted].iter().rev() {
                    if let Err(source) = entry.state.shutdown_context(&ctx) {
                        errors.push(lifecycle(entry.id, "shutdown_context", source));
                    }
                }
            });
        }
        for entry in self.entries.iter().rev() {
            if let Err(source) = entry.state.shutdown(&self.runtime) {
                errors.push(lifecycle(entry.id, "shutdown", source));
            }
        }
        finish(errors)?;
        self.entries.clear();
        self.contexts.clear();
        self.phase = Phase::Closed;
        Ok(())
    }
}

/// Async runtime-bound installation. Call [`Self::shutdown`] explicitly.
/// Cleanup failure retains options and contexts for a later shutdown attempt.
#[cfg(feature = "futures")]
#[must_use = "installed extensions require explicit shutdown"]
pub struct AsyncInstalledExtensions {
    runtime: AsyncRuntime,
    entries: Vec<AsyncEntry>,
    contexts: Vec<RetainedContext<AsyncContext>>,
    phase: Phase,
}

#[cfg(feature = "futures")]
impl AsyncInstalledExtensions {
    pub async fn setup_context(
        &mut self,
        context: &AsyncContext,
    ) -> std::result::Result<(), InstallationError> {
        self.phase.ensure_open()?;
        if !self.runtime.is_same_runtime(context.runtime()) {
            return Err(InstallationError::WrongRuntime);
        }
        context
            .async_with(async |ctx| {
                let id = ctx.as_raw().as_ptr() as usize;
                if self.contexts.iter().any(|context| context.id == id) {
                    return Err(InstallationError::ContextAlreadyInitialized);
                }
                self.contexts.push(RetainedContext {
                    id,
                    context: context.clone(),
                    attempted: 0,
                });
                let retained = self.contexts.last_mut().ok_or(InstallationError::Closed)?;
                for entry in &self.entries {
                    retained.attempted += 1;
                    entry
                        .state
                        .setup_context(&ctx)
                        .await
                        .map_err(|source| lifecycle(entry.id, "setup_context", source))?;
                }
                Ok(())
            })
            .await
            .map_err(InstallationError::Job)?
    }

    pub async fn shutdown(&mut self) -> std::result::Result<(), InstallationError> {
        if self.phase == Phase::Closed {
            return Ok(());
        }
        self.phase = Phase::Closing;
        let mut errors = Vec::new();
        for retained in self.contexts.iter().rev() {
            let result = retained
                .context
                .async_with(async |ctx| {
                    for entry in self.entries[..retained.attempted].iter().rev() {
                        if let Err(source) = entry.state.shutdown_context(&ctx).await {
                            errors.push(lifecycle(entry.id, "shutdown_context", source));
                        }
                    }
                })
                .await;
            if let Err(error) = result {
                errors.push(InstallationError::Job(error));
            }
        }
        for entry in self.entries.iter().rev() {
            if let Err(source) = drive_lifecycle(
                &self.runtime,
                entry.state.shutdown(&self.runtime),
                &mut errors,
            )
            .await
            {
                errors.push(lifecycle(entry.id, "shutdown", source));
            }
        }
        finish(errors)?;
        self.entries.clear();
        self.contexts.clear();
        self.phase = Phase::Closed;
        Ok(())
    }
}

/// Drive runtime work only while the lifecycle future needs it, never until idle.
#[cfg(feature = "futures")]
async fn drive_lifecycle(
    runtime: &AsyncRuntime,
    mut future: LifecycleFuture<'_>,
    errors: &mut Vec<InstallationError>,
) -> Result<()> {
    let mut drive = Box::pin(runtime.drive());
    std::future::poll_fn(|cx| {
        if let Poll::Ready(result) = future.as_mut().poll(cx) {
            return Poll::Ready(result);
        }
        match drive.as_mut().poll(cx) {
            Poll::Ready(Err(error)) => {
                errors.push(InstallationError::Job(error));
                cx.waker().wake_by_ref();
            }
            Poll::Ready(Ok(())) | Poll::Pending => {}
        }
        Poll::Pending
    })
    .await
}
