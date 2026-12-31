use rquickjs::{AsyncRuntime, Ctx};

use super::LifecycleFuture;
use crate::AsyncExtension;

pub(crate) trait ErasedAsyncExtension: Send + Sync {
    fn setup<'a>(&'a self, runtime: &'a AsyncRuntime) -> LifecycleFuture<'a>;
    fn setup_context<'a, 'js>(&'a self, ctx: &'a Ctx<'js>) -> LifecycleFuture<'a>;
    fn shutdown_context<'a, 'js>(&'a self, ctx: &'a Ctx<'js>) -> LifecycleFuture<'a>;
    fn shutdown<'a>(&'a self, runtime: &'a AsyncRuntime) -> LifecycleFuture<'a>;
}

struct AsyncExtensionState<M: AsyncExtension> {
    options: M::Options,
}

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

pub(crate) struct AsyncRegistration {
    pub(crate) id: &'static str,
    pub(crate) state: Box<dyn ErasedAsyncExtension>,
}

impl AsyncRegistration {
    pub(crate) fn new<M: AsyncExtension>(options: M::Options) -> Self {
        Self {
            id: M::id(),
            state: Box::new(AsyncExtensionState::<M> { options }),
        }
    }
}
