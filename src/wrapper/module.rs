use rquickjs::{
    module::{Declarations, Exports, ModuleDef},
    Ctx, Exception, JsLifetime, Result,
};

use super::{IntoModule, ModuleMeta};
use crate::{Extension, ModuleImpl};

pub struct ModuleDefWrapper<T, O>
where
    T: Extension<O, Implementation = ModuleImpl<O>>,
    for<'js> O: JsLifetime<'js>,
{
    _marker: std::marker::PhantomData<T>,
    _marker2: std::marker::PhantomData<O>,
}

impl<T, O> IntoModule<O, ModuleDefWrapper<T, O>> for T
where
    T: Extension<O, Implementation = ModuleImpl<O>>,
    for<'js> O: JsLifetime<'js> + 'static,
{
}

impl<T, O> ModuleMeta for ModuleDefWrapper<T, O>
where
    T: Extension<O, Implementation = ModuleImpl<O>>,
    for<'c> O: JsLifetime<'c> + 'static,
{
    fn name() -> &'static str {
        T::implementation().name
    }

    fn is_module() -> bool {
        true
    }
}

impl<T, O> ModuleDef for ModuleDefWrapper<T, O>
where
    T: Extension<O, Implementation = ModuleImpl<O>>,
    for<'js> O: JsLifetime<'js> + 'static,
{
    fn declare(decl: &Declarations) -> Result<()> {
        let module_impl = T::implementation();
        (module_impl.declare)(decl)
    }

    fn evaluate<'a>(ctx: &Ctx<'a>, exports: &Exports<'a>) -> Result<()> {
        let module_impl = T::implementation();
        let options = ctx.userdata::<O>().ok_or_else(|| {
            Exception::throw_reference(
                ctx,
                &format!(
                    "Missing options for extension module `{}`; call GlobalInitializer::init() in this context before importing modules",
                    module_impl.name
                ),
            )
        })?;
        (module_impl.evaluate)(ctx, exports, &options)
    }
}
