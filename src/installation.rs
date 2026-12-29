//! Explicit, runtime-bound extension installation and cleanup.
//!
//! Owners require explicit shutdown. Dropping an owner only drops ordinary Rust
//! state; it does not run lifecycle callbacks or remove a runtime promise hook.

use std::fmt;

use rquickjs::{runtime::PromiseHook, Context, Ctx, JsLifetime, Result, Runtime};

#[cfg(feature = "futures")]
use rquickjs::{AsyncContext, AsyncRuntime};
#[cfg(feature = "futures")]
use std::{future::Future, pin::Pin, task::Poll};

/// Runtime-owned Rust resources belonging to an extension.
///
/// JavaScript values belong in real context userdata, not in this state. Cleanup
/// must tolerate partially completed setup (including the failing callback), and
/// repeated cleanup when an earlier shutdown attempt failed.
///
/// `promise_hook` is taken exactly once, before setup. Its closure must tolerate
/// contexts that have not yet been initialized. `requires_async` must report
/// whether the synchronous setup/shutdown methods are insufficient.
pub trait Installation<O = ()>: Send + Sync + 'static {
    fn requires_async(&self) -> bool {
        false
    }
    fn setup(&mut self) -> Result<()> {
        Ok(())
    }
    fn init_context(&self, _ctx: &Ctx<'_>, _options: &O) -> Result<()> {
        Ok(())
    }
    fn shutdown_context(&self, _ctx: &Ctx<'_>) -> Result<()> {
        Ok(())
    }
    fn shutdown(&mut self) -> Result<()> {
        Ok(())
    }
    fn promise_hook(&mut self) -> Option<PromiseHook> {
        None
    }

    #[cfg(feature = "futures")]
    fn async_setup(&mut self) -> impl Future<Output = Result<()>> + Send {
        async { self.setup() }
    }

    #[cfg(feature = "futures")]
    fn async_shutdown(&mut self) -> impl Future<Output = Result<()>> + Send {
        async { self.shutdown() }
    }
}

impl<O> Installation<O> for () {}

/// An installation that only initializes context globals or userdata.
pub struct ContextInstallation<O = ()> {
    callback: for<'js> fn(&Ctx<'js>, &O) -> Result<()>,
}

impl<O> ContextInstallation<O> {
    pub fn new(callback: for<'js> fn(&Ctx<'js>, &O) -> Result<()>) -> Self {
        Self { callback }
    }
}

impl<O: 'static> Installation<O> for ContextInstallation<O> {
    fn init_context(&self, ctx: &Ctx<'_>, options: &O) -> Result<()> {
        (self.callback)(ctx, options)
    }
}

#[cfg(feature = "futures")]
type LifecycleFuture<'a> = Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;

trait ErasedInstallation: Send + Sync {
    fn requires_async(&self) -> bool;
    fn setup(&mut self) -> Result<()>;
    fn init_context(&self, ctx: &Ctx<'_>) -> Result<()>;
    fn shutdown_context(&self, ctx: &Ctx<'_>) -> Result<()>;
    fn shutdown(&mut self) -> Result<()>;
    fn promise_hook(&mut self) -> Option<PromiseHook>;
    #[cfg(feature = "futures")]
    fn async_setup(&mut self) -> LifecycleFuture<'_>;
    #[cfg(feature = "futures")]
    fn async_shutdown(&mut self) -> LifecycleFuture<'_>;
}

struct InstallationState<I, O> {
    installation: I,
    options: O,
}

impl<I, O> ErasedInstallation for InstallationState<I, O>
where
    I: Installation<O>,
    O: for<'js> JsLifetime<'js> + Clone + Send + Sync + 'static,
{
    fn requires_async(&self) -> bool {
        self.installation.requires_async()
    }
    fn setup(&mut self) -> Result<()> {
        self.installation.setup()
    }
    fn init_context(&self, ctx: &Ctx<'_>) -> Result<()> {
        let options = self.options.clone();
        self.installation.init_context(ctx, &options)?;
        ctx.store_userdata(options)?;
        Ok(())
    }
    fn shutdown_context(&self, ctx: &Ctx<'_>) -> Result<()> {
        self.installation.shutdown_context(ctx)
    }
    fn shutdown(&mut self) -> Result<()> {
        self.installation.shutdown()
    }
    fn promise_hook(&mut self) -> Option<PromiseHook> {
        self.installation.promise_hook()
    }
    #[cfg(feature = "futures")]
    fn async_setup(&mut self) -> LifecycleFuture<'_> {
        Box::pin(self.installation.async_setup())
    }
    #[cfg(feature = "futures")]
    fn async_shutdown(&mut self) -> LifecycleFuture<'_> {
        Box::pin(self.installation.async_shutdown())
    }
}

/// A deferred factory: constructing or building definitions never creates state.
pub(crate) struct InstallationRegistration {
    pub(crate) id: &'static str,
    factory: Box<dyn FnOnce() -> Box<dyn ErasedInstallation> + Send + Sync>,
}

impl InstallationRegistration {
    pub(crate) fn new<M, O>(options: O) -> Self
    where
        M: crate::Extension<O>,
        O: for<'js> JsLifetime<'js> + Clone + Send + Sync + 'static,
    {
        Self {
            id: M::id(),
            factory: Box::new(move || {
                Box::new(InstallationState {
                    installation: M::installation(&options),
                    options,
                })
            }),
        }
    }
}

struct Entry {
    id: &'static str,
    state: Box<dyn ErasedInstallation>,
}

fn create_states(registrations: Vec<InstallationRegistration>) -> Vec<Entry> {
    registrations
        .into_iter()
        .map(|registration| Entry {
            id: registration.id,
            state: (registration.factory)(),
        })
        .collect()
}

fn collect_hook(
    entries: &mut [Entry],
) -> std::result::Result<Option<PromiseHook>, InstallationError> {
    let mut hook = None;
    let mut first = None;
    for entry in entries {
        if let Some(next) = entry.state.promise_hook() {
            if let Some(first) = first {
                return Err(InstallationError::HookConflict {
                    first,
                    second: entry.id,
                });
            }
            first = Some(entry.id);
            hook = Some(next);
        }
    }
    Ok(hook)
}

/// Installation or cleanup failure. Multiple failures preserve lifecycle order.
#[derive(Debug)]
pub enum InstallationError {
    AsyncRequired {
        extension_id: &'static str,
    },
    WrongRuntime,
    ContextAlreadyInitialized,
    Closed,
    Closing,
    HookConflict {
        first: &'static str,
        second: &'static str,
    },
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
            Self::WrongRuntime => f.write_str("context belongs to another runtime"),
            Self::ContextAlreadyInitialized => {
                f.write_str("context initialization was already attempted")
            }
            Self::Closed => f.write_str("installation is closed"),
            Self::Closing => f.write_str("installation cleanup is incomplete"),
            Self::HookConflict { first, second } => write!(
                f,
                "extensions {first:?} and {second:?} both supply a promise hook"
            ),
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
///
/// Failed context initialization is retained and cannot be retried. Shutdown
/// failure retains all state and contexts; another shutdown retries cleanup.
#[must_use = "installed extensions require explicit shutdown"]
pub struct InstalledExtensions {
    runtime: Runtime,
    entries: Vec<Entry>,
    contexts: Vec<RetainedContext<Context>>,
    owns_hook: bool,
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
        let mut entries = create_states(self.registrations);
        for entry in &entries {
            if entry.state.requires_async() {
                return Err(InstallationError::AsyncRequired {
                    extension_id: entry.id,
                });
            }
        }
        let hook = collect_hook(&mut entries)?;
        for index in 0..entries.len() {
            if let Err(source) = entries[index].state.setup() {
                let mut errors = vec![lifecycle(entries[index].id, "setup", source)];
                for entry in entries[..=index].iter_mut().rev() {
                    if let Err(source) = entry.state.shutdown() {
                        errors.push(lifecycle(entry.id, "shutdown", source));
                    }
                }
                finish(errors)?;
            }
        }
        let owns_hook = hook.is_some();
        runtime.set_loader(self.resolver, self.loader);
        if owns_hook {
            runtime.set_promise_hook(hook);
        }
        Ok(InstalledExtensions {
            runtime: runtime.clone(),
            entries,
            contexts: Vec::new(),
            owns_hook,
            phase: Phase::Open,
        })
    }

    #[cfg(feature = "futures")]
    pub async fn async_install(
        self,
        runtime: &AsyncRuntime,
    ) -> std::result::Result<AsyncInstalledExtensions, InstallationError> {
        let mut entries = create_states(self.registrations);
        let hook = collect_hook(&mut entries)?;
        for index in 0..entries.len() {
            let mut errors = Vec::new();
            let result =
                drive_lifecycle(runtime, entries[index].state.async_setup(), &mut errors).await;
            if let Err(source) = result {
                errors.insert(0, lifecycle(entries[index].id, "async_setup", source));
            }
            if !errors.is_empty() {
                for entry in entries[..=index].iter_mut().rev() {
                    if let Err(source) =
                        drive_lifecycle(runtime, entry.state.async_shutdown(), &mut errors).await
                    {
                        errors.push(lifecycle(entry.id, "async_shutdown", source));
                    }
                }
                finish(errors)?;
            }
        }
        let owns_hook = hook.is_some();
        runtime.set_loader(self.resolver, self.loader).await;
        if owns_hook {
            runtime.set_promise_hook(hook).await;
        }
        Ok(AsyncInstalledExtensions {
            runtime: runtime.clone(),
            entries,
            contexts: Vec::new(),
            owns_hook,
            phase: Phase::Open,
        })
    }
}

impl InstalledExtensions {
    pub fn init_context(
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
                    .init_context(&ctx)
                    .map_err(|source| lifecycle(entry.id, "init_context", source))?;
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
        for entry in self.entries.iter_mut().rev() {
            if let Err(source) = entry.state.shutdown() {
                errors.push(lifecycle(entry.id, "shutdown", source));
            }
        }
        finish(errors)?;
        if self.owns_hook {
            self.runtime.set_promise_hook(None);
            self.owns_hook = false;
        }
        self.entries.clear();
        self.contexts.clear();
        self.phase = Phase::Closed;
        Ok(())
    }
}

/// Async runtime-bound installation. Dropping does not perform async cleanup.
///
/// As with [`InstalledExtensions`], explicit shutdown is retryable after failure.
#[cfg(feature = "futures")]
#[must_use = "installed extensions require explicit shutdown"]
pub struct AsyncInstalledExtensions {
    runtime: AsyncRuntime,
    entries: Vec<Entry>,
    contexts: Vec<RetainedContext<AsyncContext>>,
    owns_hook: bool,
    phase: Phase,
}

#[cfg(feature = "futures")]
impl AsyncInstalledExtensions {
    pub async fn init_context(
        &mut self,
        context: &AsyncContext,
    ) -> std::result::Result<(), InstallationError> {
        self.phase.ensure_open()?;
        if !self.runtime.is_same_runtime(context.runtime()) {
            return Err(InstallationError::WrongRuntime);
        }
        context
            .with(|ctx| {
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
                        .init_context(&ctx)
                        .map_err(|source| lifecycle(entry.id, "init_context", source))?;
                }
                Ok(())
            })
            .await
    }

    pub async fn shutdown(&mut self) -> std::result::Result<(), InstallationError> {
        if self.phase == Phase::Closed {
            return Ok(());
        }
        self.phase = Phase::Closing;
        let mut errors = Vec::new();
        for retained in self.contexts.iter().rev() {
            retained
                .context
                .with(|ctx| {
                    for entry in self.entries[..retained.attempted].iter().rev() {
                        if let Err(source) = entry.state.shutdown_context(&ctx) {
                            errors.push(lifecycle(entry.id, "shutdown_context", source));
                        }
                    }
                })
                .await;
        }
        for entry in self.entries.iter_mut().rev() {
            if let Err(source) =
                drive_lifecycle(&self.runtime, entry.state.async_shutdown(), &mut errors).await
            {
                errors.push(lifecycle(entry.id, "async_shutdown", source));
            }
        }
        finish(errors)?;
        if self.owns_hook {
            self.runtime.set_promise_hook(None).await;
            self.owns_hook = false;
        }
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
        // Poll cleanup first so unrelated runtime activity cannot delay completion.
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
