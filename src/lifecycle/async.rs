use rquickjs::{AsyncContext, AsyncRuntime, Result};
use std::{future::Future, task::Poll};

use super::{finish, LifecycleError, Phase, RetainedContext};
use crate::registration::{AsyncRegistration, LifecycleFuture};

impl<R, L> crate::loader::AsyncExtensions<R, L>
where
    R: rquickjs::loader::Resolver + 'static,
    L: rquickjs::loader::Loader + 'static,
{
    /// Set up the extensions and configure the runtime's module loader.
    ///
    /// On failure, clean up attempted extensions in reverse registration order.
    pub async fn setup(
        self,
        runtime: &AsyncRuntime,
    ) -> std::result::Result<AsyncExtensionsLifecycle, LifecycleError> {
        let entries = self.registrations;
        for index in 0..entries.len() {
            let mut errors = Vec::new();
            if let Err(source) =
                drive_lifecycle(runtime, entries[index].state.setup(runtime), &mut errors).await
            {
                errors.insert(
                    0,
                    LifecycleError::Lifecycle {
                        extension_id: entries[index].id,
                        operation: "setup",
                        source,
                    },
                );
            }
            if !errors.is_empty() {
                for entry in entries[..=index].iter().rev() {
                    if let Err(source) =
                        drive_lifecycle(runtime, entry.state.shutdown(runtime), &mut errors).await
                    {
                        errors.push(LifecycleError::Lifecycle {
                            extension_id: entry.id,
                            operation: "shutdown",
                            source,
                        });
                    }
                }
                finish(errors)?;
            }
        }
        runtime
            .set_loader(self.base.resolver, self.base.loader)
            .await;
        Ok(AsyncExtensionsLifecycle {
            runtime: runtime.clone(),
            entries,
            contexts: Vec::new(),
            phase: Phase::Open,
        })
    }
}

/// Manages extension resources and initialized contexts for an [`AsyncRuntime`].
///
/// Call [`Self::shutdown`] explicitly; dropping this value does not run cleanup.
#[must_use = "installed extensions require explicit shutdown"]
pub struct AsyncExtensionsLifecycle {
    runtime: AsyncRuntime,
    // Keep registration order and length fixed while context in use.
    // RetainedContext tracks the index of entries registered.
    entries: Vec<AsyncRegistration>,
    contexts: Vec<RetainedContext<AsyncContext>>,
    phase: Phase,
}

impl AsyncExtensionsLifecycle {
    /// Initialize the extensions in a context from this runtime before running JavaScript.
    ///
    /// A tracked context cannot be initialized again, even if its setup failed.
    pub async fn setup_context(
        &mut self,
        context: &AsyncContext,
    ) -> std::result::Result<(), LifecycleError> {
        self.phase.ensure_open()?;
        if &self.runtime != context.runtime() {
            return Err(LifecycleError::WrongRuntime);
        }
        context
            .async_with(async |ctx| {
                if self
                    .contexts
                    .iter()
                    .any(|retained| &retained.context == context)
                {
                    return Err(LifecycleError::ContextAlreadyInitialized);
                }
                self.contexts.push(RetainedContext {
                    context: context.clone(),
                    setup_end: 0,
                });
                let retained = self.contexts.last_mut().ok_or(LifecycleError::Closed)?;
                for (index, entry) in self.entries.iter().enumerate() {
                    retained.setup_end = index + 1;
                    entry.state.setup_context(&ctx).await.map_err(|source| {
                        LifecycleError::Lifecycle {
                            extension_id: entry.id,
                            operation: "setup_context",
                            source,
                        }
                    })?;
                }
                Ok(())
            })
            .await
            .map_err(LifecycleError::Job)?
    }

    /// Clean up one tracked context, leaving runtime resources and other contexts active.
    ///
    /// Accepts contexts whose setup failed. After an error or cancellation, retry
    /// with this method or [`Self::shutdown`]. Reinitializing a removed context is unsupported.
    pub async fn shutdown_context(
        &mut self,
        context: &AsyncContext,
    ) -> std::result::Result<(), LifecycleError> {
        if self.phase == Phase::Closed {
            return Err(LifecycleError::Closed);
        }
        if &self.runtime != context.runtime() {
            return Err(LifecycleError::WrongRuntime);
        }

        let index = self
            .contexts
            .iter()
            .position(|retained| &retained.context == context)
            .ok_or(LifecycleError::ContextNotInitialized)?;
        finish(self.cleanup_context(&self.contexts[index]).await)?;
        self.contexts.remove(index);
        Ok(())
    }

    async fn cleanup_context(
        &self,
        retained: &RetainedContext<AsyncContext>,
    ) -> Vec<LifecycleError> {
        let mut errors = Vec::new();
        let result = retained
            .context
            .async_with(async |ctx| {
                for entry in self.entries[..retained.setup_end].iter().rev() {
                    if let Err(source) = entry.state.shutdown_context(&ctx).await {
                        errors.push(LifecycleError::Lifecycle {
                            extension_id: entry.id,
                            operation: "shutdown_context",
                            source,
                        });
                    }
                }
            })
            .await;
        if let Err(error) = result {
            errors.push(LifecycleError::Job(error));
        }
        errors
    }

    /// Clean up tracked contexts, then runtime resources, in reverse setup order.
    ///
    /// Cleanup continues after errors; call again to retry. Once shutdown starts,
    /// no new contexts can be initialized. Successful shutdown is idempotent.
    pub async fn shutdown(&mut self) -> std::result::Result<(), LifecycleError> {
        if self.phase == Phase::Closed {
            return Ok(());
        }
        self.phase = Phase::Closing;
        let mut errors = Vec::new();
        for retained in self.contexts.iter().rev() {
            errors.extend(self.cleanup_context(retained).await);
        }
        for entry in self.entries.iter().rev() {
            if let Err(source) = drive_lifecycle(
                &self.runtime,
                entry.state.shutdown(&self.runtime),
                &mut errors,
            )
            .await
            {
                errors.push(LifecycleError::Lifecycle {
                    extension_id: entry.id,
                    operation: "shutdown",
                    source,
                });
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
async fn drive_lifecycle(
    runtime: &AsyncRuntime,
    mut future: LifecycleFuture<'_>,
    errors: &mut Vec<LifecycleError>,
) -> Result<()> {
    let mut drive = Box::pin(runtime.drive());
    std::future::poll_fn(|cx| {
        if let Poll::Ready(result) = future.as_mut().poll(cx) {
            return Poll::Ready(result);
        }
        match drive.as_mut().poll(cx) {
            Poll::Ready(Err(error)) => {
                errors.push(LifecycleError::Job(error));
                cx.waker().wake_by_ref();
            }
            Poll::Ready(Ok(())) | Poll::Pending => {}
        }
        Poll::Pending
    })
    .await
}
