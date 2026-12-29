/// Define an unconfigured context-only extension with an explicit extension ID.
#[macro_export]
macro_rules! globals_only {
    ($name:ident, $extension_id:expr, |$globals:ident| { $($t:tt)* }) => {
        impl $crate::Extension for $name {
            fn id() -> &'static str {
                $extension_id
            }

            fn installation(_: &()) -> impl $crate::Installation<()> {
                $crate::ContextInstallation::new(|ctx, _| {
                    let $globals = &ctx.globals();
                    $($t)*
                })
            }

            fn options(self) {}
        }
    };
}
