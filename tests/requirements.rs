use rquickjs_extension::{
    globals_only, BuildError, Extension, ExtensionScope, Extensions, ExtensionsBuilder, Module,
};

struct Native<const REQUIRES: bool>;

impl<const REQUIRES: bool> Native<REQUIRES> {
    const MODULE: Module = Module {
        name: if REQUIRES { "consumer" } else { "provider" },
        declare: |_| Ok(()),
        evaluate: |_, _, _| panic!("requirements must not evaluate modules"),
    };
}

impl<const REQUIRES: bool> Extension for Native<REQUIRES> {
    type Options = ();

    fn id() -> &'static str {
        if REQUIRES {
            "consumer-extension"
        } else {
            "provider-extension"
        }
    }

    fn module() -> Option<&'static Module> {
        Some(&Self::MODULE)
    }

    fn required_extensions() -> &'static [&'static str] {
        if REQUIRES {
            &["provider-extension"]
        } else {
            &[]
        }
    }
}

struct GlobalProvider;
globals_only!(GlobalProvider, "provider-extension", |_globals| { Ok(()) });

struct GlobalConsumer<const SELF: bool>;

impl<const SELF: bool> Extension for GlobalConsumer<SELF> {
    type Options = ();

    fn id() -> &'static str {
        "global-consumer"
    }

    fn required_extensions() -> &'static [&'static str] {
        if SELF {
            &["global-consumer"]
        } else {
            &["provider-extension", "consumer-extension"]
        }
    }
}

fn assert_missing(
    builder: ExtensionsBuilder,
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
        Extensions::builder().with_extension_named::<Native<true>>((), "renamed-consumer"),
        Extensions::builder()
            .with_extension::<Native<true>>(())
            .with_scope(ExtensionScope::new().with_extension::<GlobalProvider>(())),
    ] {
        assert_missing(builder, "consumer-extension", "provider-extension");
    }
    assert_missing(
        Extensions::builder()
            .with_extension::<Native<false>>(())
            .with_extension_named::<GlobalConsumer<false>>((), "renamed-globals")
            .with_extension::<Native<true>>(()),
        "global-consumer",
        "consumer-extension",
    );
    assert_missing(
        Extensions::builder().with_extension::<GlobalConsumer<true>>(()),
        "global-consumer",
        "global-consumer",
    );
}

#[test]
fn matching_import_names_do_not_satisfy_extension_requirements() {
    for builder in [
        Extensions::builder().with_extension_named::<Native<false>>((), "consumer-extension"),
        Extensions::builder().with_scope(
            ExtensionScope::new()
                .with_optional_prefix("consumer-")
                .with_extension_named::<Native<false>>((), "extension"),
        ),
    ] {
        assert_missing(
            builder.with_extension::<GlobalConsumer<false>>(()),
            "global-consumer",
            "consumer-extension",
        );
    }
}
