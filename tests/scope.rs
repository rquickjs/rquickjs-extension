use rquickjs::{
    loader::{BuiltinLoader, BuiltinResolver},
    Context, Ctx, Module as JsModule, Object, Promise, Runtime,
};
use rquickjs_extension::{
    BuildError, ContextInstallation, Extension, ExtensionBuilder, ExtensionScope, Installation,
    Module,
};

struct Native;

impl Extension for Native {
    fn id() -> &'static str {
        "native"
    }

    fn module() -> Option<&'static Module> {
        Some(&Module {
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
        })
    }

    fn options(self) {}
}

struct Global(&'static str);

impl Extension<String> for Global {
    fn id() -> &'static str {
        "global"
    }

    fn options(self) -> String {
        self.0.to_string()
    }

    fn installation(_: &String) -> impl Installation<String> + 'static {
        ContextInstallation::new(|ctx, options: &String| {
            let globals = ctx.globals();
            let mut order = globals
                .get::<_, Option<String>>("initialization")?
                .unwrap_or_default();
            order.push_str(options);
            order.push(';');
            globals.set("initialization", order)
        })
    }
}

fn assert_module(ctx: &Ctx<'_>, source: &str) {
    let (module, evaluation) = JsModule::declare(ctx.clone(), "app/main.js", source)
        .unwrap()
        .eval()
        .unwrap();
    evaluation.finish::<()>().unwrap();
    assert!(module.get::<_, bool>("ok").unwrap());
}

#[test]
fn aliases_share_one_module_per_context_but_subpaths_are_distinct() {
    let extensions = ExtensionBuilder::new()
        .with_scope(
            ExtensionScope::new()
                .with_optional_prefix("node:")
                .with_extension_named(Native, "fs")
                .with_extension_named(Native, "fs/promises"),
        )
        .build()
        .unwrap();
    let runtime = Runtime::new().unwrap();
    let mut owner = extensions.install(&runtime).unwrap();
    let first = Context::full(&runtime).unwrap();
    let second = Context::full(&runtime).unwrap();

    for (context, first_name, second_name) in
        [(&first, "node:fs", "fs"), (&second, "fs", "node:fs")]
    {
        owner.init_context(context).unwrap();
        context.with(|ctx| {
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
    owner.shutdown().unwrap();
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
    let extensions = builder.build().unwrap().with_loader(
        BuiltinResolver::default().with_module("node:external"),
        BuiltinLoader::default().with_module("node:external", "export const value = 42;"),
    );
    let runtime = Runtime::new().unwrap();
    let mut owner = extensions.install(&runtime).unwrap();
    let context = Context::full(&runtime).unwrap();
    owner.init_context(&context).unwrap();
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
            assert_module(
                &ctx,
                &format!(
                    "import * as a from '{public}'; import * as b from '{canonical}'; export const ok = a === b;"
                ),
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
            "./node:fs",
        ] {
            let import: Promise = JsModule::import(&ctx, unknown).unwrap();
            assert!(import.finish::<Object>().is_err(), "unexpected import for {unknown}");
            ctx.catch();
        }
        assert_module(
            &ctx,
            r#"
            import { value } from "node:external";
            export const ok = value === 42;
        "#,
        );
    });
    owner.shutdown().unwrap();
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
    let extensions = ExtensionBuilder::new()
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
    let mut owner = extensions.install(&runtime).unwrap();
    let first = Context::full(&runtime).unwrap();
    let second = Context::full(&runtime).unwrap();
    for context in [&first, &second] {
        owner.init_context(context).unwrap();
        context.with(|ctx| {
            assert_eq!(
                ctx.eval::<String, _>("initialization").unwrap(),
                "before;scoped;named;same-name;after;"
            );
            assert_module(
                &ctx,
                "import * as fs from 'node:fs'; export const ok = typeof fs.token === 'object';",
            );
            for absent in ["", "node:", "globals-only", "node:globals-only"] {
                let import: Promise = JsModule::import(&ctx, absent).unwrap();
                assert!(
                    import.finish::<Object>().is_err(),
                    "unexpected import for {absent}"
                );
                ctx.catch();
            }
        });
    }
    owner.shutdown().unwrap();
}
