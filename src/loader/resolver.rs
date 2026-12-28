use std::collections::HashMap;

use rquickjs::{
    loader::{BuiltinResolver, ImportAttributes, Resolver},
    Ctx, Error, Result,
};

/// Rquickjs [`Resolver`](rquickjs::loader::Resolver) for modules
/// defined using [`Extension`](crate::Extension).
pub struct ModuleResolver {
    inner: BuiltinResolver,
    names: HashMap<String, &'static str>,
}

impl ModuleResolver {
    pub(crate) fn new(names: HashMap<String, &'static str>) -> Self {
        let mut resolver = BuiltinResolver::default();
        for name in names.keys() {
            resolver.add_module(name);
        }

        Self {
            inner: resolver,
            names,
        }
    }
}

impl Resolver for ModuleResolver {
    fn resolve<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        base: &str,
        name: &str,
        attributes: Option<ImportAttributes<'js>>,
    ) -> Result<String> {
        let resolved = self.inner.resolve(ctx, base, name, attributes)?;
        self.names
            .get(&resolved)
            .map(|canonical| (*canonical).to_string())
            .ok_or_else(|| Error::new_resolving(base, name))
    }
}
