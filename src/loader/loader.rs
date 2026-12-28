use std::collections::HashMap;

use rquickjs::{
    loader::{ImportAttributes, Loader},
    Ctx, Error, Module, Result,
};

use super::ModuleLoadFn;

/// Rquickjs [`Loader`](rquickjs::loader::Loader) for modules
/// defined using [`Extension`](crate::Extension).
pub struct ModuleLoader {
    modules: HashMap<&'static str, ModuleLoadFn>,
}

impl ModuleLoader {
    pub(crate) fn new(modules: HashMap<&'static str, ModuleLoadFn>) -> Self {
        Self { modules }
    }
}

impl Loader for ModuleLoader {
    fn load<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        path: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> Result<Module<'js>> {
        let load = self
            .modules
            .get(path)
            .ok_or_else(|| Error::new_loading(path))?;

        (load)(ctx.clone(), Vec::from(path))
    }
}
