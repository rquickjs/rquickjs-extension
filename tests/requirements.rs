use rquickjs::{Object, Result};
use rquickjs_extension::{
    globals_only, BuildError, Extension, ExtensionBuilder, ExtensionScope, GlobalsOnly, ModuleImpl,
};

struct Native<const REQUIRES: bool>;

impl<const REQUIRES: bool> Native<REQUIRES> {
    const MODULE: ModuleImpl = ModuleImpl {
        name: if REQUIRES { "consumer" } else { "provider" },
        declare: |_| Ok(()),
        evaluate: |_, _, _| panic!("requirements must not evaluate modules"),
    };
}

impl<const REQUIRES: bool> Extension for Native<REQUIRES> {
    type Implementation = ModuleImpl;

    fn id() -> &'static str {
        if REQUIRES {
            "consumer-extension"
        } else {
            "provider-extension"
        }
    }

    fn implementation() -> &'static Self::Implementation {
        &Self::MODULE
    }

    fn required_extensions() -> &'static [&'static str] {
        if REQUIRES {
            &["provider-extension"]
        } else {
            &[]
        }
    }

    fn options(self) {}
}

struct GlobalProvider;
globals_only!(GlobalProvider, "provider-extension", |_globals| { Ok(()) });

struct GlobalConsumer<const SELF: bool>;

impl<const SELF: bool> Extension for GlobalConsumer<SELF> {
    type Implementation = GlobalsOnly;

    fn id() -> &'static str {
        "global-consumer"
    }

    fn implementation() -> &'static Self::Implementation {
        &GlobalsOnly
    }

    fn required_extensions() -> &'static [&'static str] {
        if SELF {
            &["global-consumer"]
        } else {
            &["provider-extension", "consumer-extension"]
        }
    }

    fn options(self) {}
}

fn assert_missing(
    builder: ExtensionBuilder,
    extension_id: &'static str,
    required_extension_id: &'static str,
) {
    assert_eq!(
        builder.build().err(),
        Some(BuildError::MissingRequiredExtension {
            extension_id,
            required_extension_id
        })
    );
}

#[test]
fn missing_late_and_self_requirements_are_rejected() {
    for builder in [
        ExtensionBuilder::new().with_extension_named(Native::<true>, "renamed-consumer"),
        ExtensionBuilder::new()
            .with_extension(Native::<true>)
            .with_scope(ExtensionScope::new().with_extension(GlobalProvider)),
    ] {
        assert_missing(builder, "consumer-extension", "provider-extension");
    }
    assert_missing(
        ExtensionBuilder::new()
            .with_extension(Native::<false>)
            .with_extension_named(GlobalConsumer::<false>, "renamed-globals")
            .with_extension(Native::<true>),
        "global-consumer",
        "consumer-extension",
    );
    assert_missing(
        ExtensionBuilder::new().with_extension(GlobalConsumer::<true>),
        "global-consumer",
        "global-consumer",
    );
}

#[test]
fn matching_import_names_do_not_satisfy_extension_requirements() {
    for builder in [
        ExtensionBuilder::new().with_extension_named(Native::<false>, "consumer-extension"),
        ExtensionBuilder::new().with_scope(
            ExtensionScope::new()
                .with_optional_prefix("consumer-")
                .with_extension_named(Native::<false>, "extension"),
        ),
    ] {
        assert_missing(
            builder.with_extension(GlobalConsumer::<false>),
            "global-consumer",
            "consumer-extension",
        );
    }
}
