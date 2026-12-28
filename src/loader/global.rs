use rquickjs::{Ctx, Result};

use super::GlobalLoadFn;

/// Reusable global initializer that MUST be called in each context before any user code is run.
pub struct GlobalInitializer {
    globals: Vec<GlobalLoadFn>,
}

impl GlobalInitializer {
    pub(crate) fn new(globals: Vec<GlobalLoadFn>) -> Self {
        Self { globals }
    }

    /// Initialize a context with a fresh clone of each extension's options.
    ///
    /// The initializer can be reused for other contexts. This does not make
    /// repeated initialization of the same context idempotent; global callbacks
    /// run on every call. Errors can leave the target context partially initialized.
    pub fn init(&self, ctx: &Ctx) -> Result<()> {
        let globals_obj = ctx.globals();
        for globals_fn in &self.globals {
            globals_fn(ctx, &globals_obj)?;
        }
        Ok(())
    }
}
