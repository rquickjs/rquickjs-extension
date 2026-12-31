use rquickjs::{module::Exports, Ctx, Exception, JsLifetime, Result};

use crate::Module;

#[cfg(feature = "futures")]
pub(crate) use self::r#async::AsyncModuleDef;
pub(crate) use self::sync::ModuleDef;

#[cfg(feature = "futures")]
mod r#async;
mod sync;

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
