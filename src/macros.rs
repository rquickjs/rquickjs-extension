/// Define an extension that sets context globals using `()` options.
///
/// Implements [`Extension`](crate::Extension) and, with the `futures` feature,
/// `AsyncExtension`. The callback receives the context's global object.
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

        $crate::__globals_only_async!($name);
    };
}

#[cfg(feature = "futures")]
#[doc(hidden)]
#[macro_export]
macro_rules! __globals_only_async {
    ($name:ident) => {
        impl $crate::AsyncExtension for $name {
            type Options = <Self as $crate::Extension>::Options;

            fn id() -> &'static str {
                <Self as $crate::Extension>::id()
            }

            async fn setup_context(
                ctx: &rquickjs::Ctx<'_>,
                options: &Self::Options,
            ) -> rquickjs::Result<()> {
                <Self as $crate::Extension>::setup_context(ctx, options)
            }
        }
    };
}

#[cfg(not(feature = "futures"))]
#[doc(hidden)]
#[macro_export]
macro_rules! __globals_only_async {
    ($name:ident) => {};
}
