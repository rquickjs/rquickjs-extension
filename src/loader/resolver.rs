use std::collections::HashSet;

use rquickjs::{
    loader::{BuiltinResolver, ImportAttributes, Resolver},
    Ctx, Result,
};

/// Rquickjs [`Resolver`](rquickjs::loader::Resolver) for modules
/// defined using [`Extension`](crate::Extension).
pub struct ModuleResolver {
    inner: BuiltinResolver,
}

impl ModuleResolver {
    pub(crate) fn new(names: HashSet<&'static str>) -> Self {
        let mut resolver = BuiltinResolver::default();
        for name in names {
            resolver.add_module(name);
        }

        Self { inner: resolver }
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
        self.inner.resolve(ctx, base, name, attributes)
    }
}
