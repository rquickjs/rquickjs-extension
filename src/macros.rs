/// Define an unconfigured context-only extension with an explicit extension ID.
#[macro_export]
macro_rules! globals_only {
    ($name:ident, $extension_id:expr, |$globals:ident| { $($t:tt)* }) => {
        impl $crate::Extension for $name {
            type Options = ();

            fn id() -> &'static str {
                $extension_id
            }

            fn setup_context(
                ctx: &rquickjs::Ctx<'_>,
                _: &Self::Options,
            ) -> rquickjs::Result<()> {
                let $globals = &ctx.globals();
                $($t)*
            }

        }
    };
}
