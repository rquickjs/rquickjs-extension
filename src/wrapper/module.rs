use rquickjs::{
    module::{Declarations, Exports, ModuleDef},
    Ctx, Error, Exception, JsLifetime, Result,
};

#[cfg(feature = "futures")]
use crate::AsyncExtension;
use crate::{Extension, Module};

pub(crate) struct ModuleDefWrapper<T> {
    _marker: std::marker::PhantomData<T>,
}

impl<T> ModuleDef for ModuleDefWrapper<T>
where
    T: Extension,
{
    fn declare(decl: &Declarations) -> Result<()> {
        let module = T::module().ok_or_else(|| Error::new_loading(T::id()))?;
        (module.declare)(decl)
    }

    fn evaluate<'js>(ctx: &Ctx<'js>, exports: &Exports<'js>) -> Result<()> {
        let module = T::module().ok_or_else(|| Error::new_loading(T::id()))?;
        evaluate_module(ctx, exports, T::id(), module)
    }
}

#[cfg(feature = "futures")]
pub(crate) struct AsyncModuleDefWrapper<T> {
    _marker: std::marker::PhantomData<T>,
}

#[cfg(feature = "futures")]
impl<T> ModuleDef for AsyncModuleDefWrapper<T>
where
    T: AsyncExtension,
{
    fn declare(decl: &Declarations) -> Result<()> {
        let module = T::module().ok_or_else(|| Error::new_loading(T::id()))?;
        (module.declare)(decl)
    }

    fn evaluate<'js>(ctx: &Ctx<'js>, exports: &Exports<'js>) -> Result<()> {
        let module = T::module().ok_or_else(|| Error::new_loading(T::id()))?;
        evaluate_module(ctx, exports, T::id(), module)
    }
}

fn evaluate_module<'js, O>(
    ctx: &Ctx<'js>,
    exports: &Exports<'js>,
    extension_id: &'static str,
    module: &Module<O>,
) -> Result<()>
where
    O: JsLifetime<'js> + 'static,
{
    let options = ctx.userdata::<O>().ok_or_else(|| {
        Exception::throw_reference(
            ctx,
            &format!(
                "Missing options for extension `{extension_id}`; call setup_context() on the installed extensions before importing modules",
            ),
        )
    })?;
    (module.evaluate)(ctx, exports, &options)
}
