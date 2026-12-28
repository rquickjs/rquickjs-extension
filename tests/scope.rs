use rquickjs::{
    loader::{BuiltinLoader, BuiltinResolver, Resolver},
    Context, Ctx, Error, Module, Object, Result, Runtime,
};
use rquickjs_extension::{
    BuildError, Extension, ExtensionBuilder, ExtensionScope, GlobalsOnly, ModuleImpl,
};

struct Native;

impl Extension for Native {
    type Implementation = ModuleImpl;

    fn id() -> &'static str {
        "native"
    }

    fn implementation() -> &'static Self::Implementation {
        &ModuleImpl {
            name: "native",
            declare: |declarations| {
                declarations.declare("token")?;
                Ok(())
            },
            evaluate: |ctx, exports, _| {
                ctx.eval::<(), _>("globalThis.evaluations = (globalThis.evaluations ?? 0) + 1")?;
                exports.export("token", Object::new(ctx.clone())?)?;
                Ok(())
            },
        }
    }

    fn options(self) {}
}

struct Global(&'static str);

impl Extension<String> for Global {
    type Implementation = GlobalsOnly;

    fn id() -> &'static str {
        "global"
    }

    fn implementation() -> &'static Self::Implementation {
        &GlobalsOnly
    }

    fn options(self) -> String {
        self.0.to_string()
    }

    fn globals(globals: &Object<'_>, options: &String) -> Result<()> {
        let mut order = globals
            .get::<_, Option<String>>("initialization")?
            .unwrap_or_default();
        order.push_str(options);
        order.push(';');
        globals.set("initialization", order)
    }
}

fn assert_module(ctx: &Ctx<'_>, source: &str) {
    let (module, evaluation) = Module::declare(ctx.clone(), "test", source)
        .unwrap()
        .eval()
        .unwrap();
    evaluation.finish::<()>().unwrap();
    assert!(module.get::<_, bool>("ok").unwrap());
}

#[test]
fn aliases_share_one_module_per_context_but_subpaths_are_distinct() {
    let (loader, resolver, initializer) = ExtensionBuilder::new()
        .with_scope(
            ExtensionScope::new()
                .with_optional_prefix("node:")
                .with_extension_named(Native, "fs")
                .with_extension_named(Native, "fs/promises"),
        )
        .build()
        .unwrap();
    let runtime = Runtime::new().unwrap();
    runtime.set_loader(resolver, loader);
    let first = Context::full(&runtime).unwrap();
    let second = Context::full(&runtime).unwrap();

    for (context, first_name, second_name) in
        [(&first, "node:fs", "fs"), (&second, "fs", "node:fs")]
    {
        context.with(|ctx| {
            initializer.init(&ctx).unwrap();
            assert_module(
                &ctx,
                &format!(
                    r#"
                import * as a from "{first_name}";
                import * as b from "{second_name}";
                import * as promises from "fs/promises";
                import * as prefixedPromises from "node:fs/promises";
                const dynamic = await import("node:fs");
                const fresh = !('visited' in a.token);
                a.token.visited = true;
                export const ok = a === b && a === dynamic && b.token.visited
                    && promises === prefixedPromises && a.token !== promises.token
                    && fresh && globalThis.evaluations === 2;
            "#
                ),
            );
        });
    }
}

#[test]
fn scopes_limit_public_names_and_preserve_resolver_fallback() {
    let mut node = ExtensionScope::new()
        .with_optional_prefix("old:")
        .with_extension_named(Native, "fs")
        .with_optional_prefix("node:");
    node.add_extension_named(Native, "fs/promises");
    let mut web = ExtensionScope::new().with_optional_prefix("web:");
    web.add_extension(Native);
    let mut builder = ExtensionBuilder::new().with_extension_named(Native, "sqlite");
    builder.add_scope(node).add_scope(web).add_scope(
        ExtensionScope::new()
            .with_optional_prefix("")
            .with_extension_named(Native, "plain"),
    );
    let (loader, mut resolver, initializer) = builder.build().unwrap();
    let runtime = Runtime::new().unwrap();
    let context = Context::full(&runtime).unwrap();
    context.with(|ctx| {
        for (public, canonical) in [
            ("fs", "fs"),
            ("node:fs", "fs"),
            ("fs/promises", "fs/promises"),
            ("node:fs/promises", "fs/promises"),
            ("native", "native"),
            ("web:native", "native"),
            ("sqlite", "sqlite"),
            ("plain", "plain"),
            ("../fs", "fs"),
            ("../node:fs", "fs"),
        ] {
            assert_eq!(
                resolver.resolve(&ctx, "app/main.js", public, None).unwrap(),
                canonical
            );
        }
        for unknown in [
            "node:sqlite",
            "node:native",
            "web:fs",
            "node:plain",
            "old:fs",
            "node:node:fs",
            "node:missing",
            "node:external",
            "./node:fs",
        ] {
            assert!(
                matches!(
                    resolver.resolve(&ctx, "app/main.js", unknown, None),
                    Err(Error::Resolving { .. })
                ),
                "unexpected resolution for {unknown}"
            );
        }
    });

    runtime.set_loader(
        (
            resolver,
            BuiltinResolver::default().with_module("node:external"),
        ),
        (
            loader,
            BuiltinLoader::default().with_module("node:external", "export const value = 42;"),
        ),
    );
    context.with(|ctx| {
        initializer.init(&ctx).unwrap();
        assert_module(
            &ctx,
            r#"
            import { value } from "node:external";
            export const ok = value === 42;
        "#,
        );
    });
}

#[test]
fn duplicate_public_names_are_rejected_regardless_of_registration_order() {
    for (first_prefix, first_name, second_prefix, second_name, duplicate) in [
        (None, "fs", None, "fs", "fs"),
        (Some("node:"), "fs", None, "fs", "fs"),
        (Some("node:"), "fs", None, "node:fs", "node:fs"),
        (Some("node:"), "fs", Some("web:"), "fs", "fs"),
        (Some("node:"), "fs", Some("web:"), "node:fs", "node:fs"),
        (Some("a"), "bc", Some("ab"), "c", "abc"),
    ] {
        for reverse in [false, true] {
            let mut registrations = [(first_prefix, first_name), (second_prefix, second_name)];
            if reverse {
                registrations.reverse();
            }
            let mut builder = ExtensionBuilder::new();
            for (prefix, name) in registrations {
                if let Some(prefix) = prefix {
                    builder.add_scope(
                        ExtensionScope::new()
                            .with_optional_prefix(prefix)
                            .with_extension_named(Native, name),
                    );
                } else {
                    builder.add_extension_named(Native, name);
                }
            }
            assert_eq!(
                builder.build().err(),
                Some(BuildError::DuplicateName {
                    name: duplicate.to_string()
                })
            );
        }
    }
    for (first, second, duplicate) in [("fs", "fs", "fs"), ("fs", "node:fs", "node:fs")] {
        let result = ExtensionBuilder::new()
            .with_scope(
                ExtensionScope::new()
                    .with_optional_prefix("node:")
                    .with_extension_named(Native, first)
                    .with_extension_named(Native, second),
            )
            .build();
        assert_eq!(
            result.err(),
            Some(BuildError::DuplicateName {
                name: duplicate.to_string()
            })
        );
    }
}

#[test]
fn scoped_globals_preserve_initialization_order_without_registering_names() {
    let (_, mut resolver, initializer) = ExtensionBuilder::new()
        .with_extension(Global("before"))
        .with_scope(
            ExtensionScope::new()
                .with_optional_prefix("node:")
                .with_extension(Global("scoped"))
                .with_extension_named(Global("named"), "globals-only")
                .with_extension_named(Global("same-name"), "fs")
                .with_extension_named(Native, "fs"),
        )
        .with_extension(Global("after"))
        .build()
        .unwrap();
    let runtime = Runtime::new().unwrap();
    let first = Context::full(&runtime).unwrap();
    let second = Context::full(&runtime).unwrap();
    for context in [&first, &second] {
        context.with(|ctx| {
            initializer.init(&ctx).unwrap();
            assert_eq!(
                ctx.eval::<String, _>("initialization").unwrap(),
                "before;scoped;named;same-name;after;"
            );
            assert_eq!(
                resolver.resolve(&ctx, "test", "node:fs", None).unwrap(),
                "fs"
            );
            for absent in ["", "node:", "globals-only", "node:globals-only"] {
                assert!(resolver.resolve(&ctx, "test", absent, None).is_err());
            }
        });
    }
}
