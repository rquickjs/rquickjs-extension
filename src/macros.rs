/// Define an unconfigured globals-only extension with an explicit extension ID.
#[macro_export]
macro_rules! globals_only {
    ($name:ident, $extension_id:expr, |$globals:ident| { $($t:tt)* }) => {
        impl Extension for $name {
            type Implementation = GlobalsOnly;

            fn id() -> &'static str {
                $extension_id
            }

            fn globals(globals: &Object<'_>, _options: &()) -> Result<()> {
                (|$globals: &Object<'_>| {
                    $($t)*
                })(globals)
            }

            fn implementation() -> &'static Self::Implementation {
                &GlobalsOnly
            }

            fn options(self) -> () {}
        }
    };
}
