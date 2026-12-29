use rquickjs::{
    module::{Declarations, Exports, ModuleDef},
    Ctx, Error, Exception, JsLifetime, Result,
};

use crate::Extension;

pub(crate) struct ModuleDefWrapper<T, O> {
    _marker: std::marker::PhantomData<(T, O)>,
}

impl<T, O> ModuleDef for ModuleDefWrapper<T, O>
where
    T: Extension<O>,
    for<'js> O: JsLifetime<'js> + 'static,
{
    fn declare(decl: &Declarations) -> Result<()> {
        let module = T::module().ok_or_else(|| Error::new_loading(T::id()))?;
        (module.declare)(decl)
    }

    fn evaluate<'js>(ctx: &Ctx<'js>, exports: &Exports<'js>) -> Result<()> {
        let module = T::module().ok_or_else(|| Error::new_loading(T::id()))?;
        let options = ctx.userdata::<O>().ok_or_else(|| {
            Exception::throw_reference(
                ctx,
                &format!(
                    "Missing options for extension `{}`; call init_context() on the installed extensions before importing modules",
                    T::id()
                ),
            )
        })?;
        (module.evaluate)(ctx, exports, &options)
    }
}
