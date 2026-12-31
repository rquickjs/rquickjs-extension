use rquickjs::{Context, Runtime};

use super::{finish, LifecycleError, Phase, RetainedContext};
use crate::registration::SyncRegistration;

/// Manages extension resources and initialized contexts for a [`Runtime`].
///
/// Call [`Self::shutdown`] explicitly; dropping this value does not run cleanup.
#[must_use = "installed extensions require explicit shutdown"]
pub struct ExtensionsLifecycle {
    runtime: Runtime,
    // Keep registration order and length fixed while context in use.
    // RetainedContext tracks the index of entries registered.
    entries: Vec<SyncRegistration>,
    contexts: Vec<RetainedContext<Context>>,
    phase: Phase,
}

impl<R, L> crate::loader::Extensions<R, L>
where
    R: rquickjs::loader::Resolver + 'static,
    L: rquickjs::loader::Loader + 'static,
{
    /// Set up the extensions and configure the runtime's module loader.
    ///
    /// On failure, clean up attempted extensions in reverse registration order.
    pub fn setup(
        self,
        runtime: &Runtime,
    ) -> std::result::Result<ExtensionsLifecycle, LifecycleError> {
        let entries = self.registrations;
        for index in 0..entries.len() {
            if let Err(source) = entries[index].state.setup(runtime) {
                let mut errors = vec![LifecycleError::Lifecycle {
                    extension_id: entries[index].id,
                    operation: "setup",
                    source,
                }];
                for entry in entries[..=index].iter().rev() {
                    if let Err(source) = entry.state.shutdown(runtime) {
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
        runtime.set_loader(self.base.resolver, self.base.loader);
        Ok(ExtensionsLifecycle {
            runtime: runtime.clone(),
            entries,
            contexts: Vec::new(),
            phase: Phase::Open,
        })
    }
}

impl ExtensionsLifecycle {
    /// Initialize the extensions in a context from this runtime before running JavaScript.
    ///
    /// A tracked context cannot be initialized again, even if its setup failed.
    pub fn setup_context(&mut self, context: &Context) -> std::result::Result<(), LifecycleError> {
        self.phase.ensure_open()?;
        if &self.runtime != context.runtime() {
            return Err(LifecycleError::WrongRuntime);
        }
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
        context.with(|ctx| {
            for (index, entry) in self.entries.iter().enumerate() {
                retained.setup_end = index + 1;
                entry
                    .state
                    .setup_context(&ctx)
                    .map_err(|source| LifecycleError::Lifecycle {
                        extension_id: entry.id,
                        operation: "setup_context",
                        source,
                    })?;
            }
            Ok(())
        })
    }

    /// Clean up one tracked context, leaving runtime resources and other contexts active.
    ///
    /// Accepts contexts whose setup failed. On error, retry with this method or
    /// [`Self::shutdown`]. Reinitializing a successfully removed context is unsupported.
    pub fn shutdown_context(
        &mut self,
        context: &Context,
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
        finish(self.cleanup_context(&self.contexts[index]))?;
        self.contexts.remove(index);
        Ok(())
    }

    fn cleanup_context(&self, retained: &RetainedContext<Context>) -> Vec<LifecycleError> {
        let mut errors = Vec::new();
        retained.context.with(|ctx| {
            for entry in self.entries[..retained.setup_end].iter().rev() {
                if let Err(source) = entry.state.shutdown_context(&ctx) {
                    errors.push(LifecycleError::Lifecycle {
                        extension_id: entry.id,
                        operation: "shutdown_context",
                        source,
                    });
                }
            }
        });
        errors
    }

    /// Clean up tracked contexts, then runtime resources, in reverse setup order.
    ///
    /// Cleanup continues after errors; call again to retry. Once shutdown starts,
    /// no new contexts can be initialized. Successful shutdown is idempotent.
    pub fn shutdown(&mut self) -> std::result::Result<(), LifecycleError> {
        if self.phase == Phase::Closed {
            return Ok(());
        }
        self.phase = Phase::Closing;
        let mut errors = Vec::new();
        for retained in self.contexts.iter().rev() {
            errors.extend(self.cleanup_context(retained));
        }
        for entry in self.entries.iter().rev() {
            if let Err(source) = entry.state.shutdown(&self.runtime) {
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
