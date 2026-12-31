use rquickjs::{Ctx, Result, Runtime};

use crate::Extension;

pub(crate) trait ErasedExtension: Send + Sync {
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

pub(crate) struct SyncRegistration {
    pub(crate) id: &'static str,
    pub(crate) state: Box<dyn ErasedExtension>,
}

impl SyncRegistration {
    pub(crate) fn new<M: Extension>(options: M::Options) -> Self {
        Self {
            id: M::id(),
            state: Box::new(ExtensionState::<M> { options }),
        }
    }
}
