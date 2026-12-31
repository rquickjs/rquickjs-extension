use rquickjs::{
    module::{Declarations, Exports, ModuleDef as JsModuleDef},
    Ctx, Error, Result,
};

use super::evaluate_module;
use crate::AsyncExtension;

pub(crate) struct AsyncModuleDef<T> {
    _marker: std::marker::PhantomData<T>,
}

impl<T> JsModuleDef for AsyncModuleDef<T>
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
