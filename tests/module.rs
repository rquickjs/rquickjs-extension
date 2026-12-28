use rquickjs::{AsyncContext, AsyncRuntime, Module, Object, Result};
use rquickjs_extension::{Extension, ExtensionBuilder, ModuleImpl};

use self::common::{Printer, PrinterOptions};

mod common;

struct PrinterExtension {
    options: PrinterOptions,
}

impl PrinterExtension {
    pub fn new<T: Into<String>>(target: T) -> Self {
        Self {
            options: PrinterOptions {
                target: target.into(),
            },
        }
    }
}

impl Extension<PrinterOptions> for PrinterExtension {
    type Implementation = ModuleImpl<PrinterOptions>;

    fn id() -> &'static str {
        "printer-extension"
    }

    fn implementation() -> &'static Self::Implementation {
        &ModuleImpl {
            declare: |decl| {
                decl.declare("default")?;
                Ok(())
            },
            evaluate: |_ctx, exports, options| {
                exports.export("default", Printer::new(options.target.clone()))?;
                Ok(())
            },
            name: "printer",
        }
    }

    fn options(self) -> PrinterOptions {
        self.options
    }

    fn globals(globals: &Object<'_>, options: &PrinterOptions) -> Result<()> {
        // On a fresh context, options are passed directly, not installed before setup.
        assert!(globals.ctx().userdata::<PrinterOptions>().is_none());
        globals.set("global_printer", Printer::new(options.target.clone()))?;
        Ok(())
    }
}

#[tokio::test]
async fn test_extension() {
    for (name, target) in [("printer", "john"), ("custom_printer", "arnold")] {
        let rt = AsyncRuntime::new().unwrap();
        let extension = PrinterExtension::new(target);
        let builder = ExtensionBuilder::new();
        let builder = if name == "printer" {
            builder.with_extension(extension)
        } else {
            builder.with_extension_named(extension, name)
        };
        let (loader, resolver, initializer) = builder.build().unwrap();
        rt.set_loader(resolver, loader).await;
        let ctx = AsyncContext::full(&rt).await.unwrap();

        ctx.async_with(async move |ctx| {
            initializer.init(&ctx).unwrap();
            assert_eq!(ctx.userdata::<PrinterOptions>().unwrap().target, target);
            assert!(ctx.runtime_userdata::<PrinterOptions>().is_none());
            assert_eq!(
                ctx.eval::<String, _>("global_printer.print()").unwrap(),
                format!("hello {target}")
            );

            let (module, evaluation) = Module::declare(
                ctx.clone(),
                "test",
                format!("import printer from '{name}'; export const result = printer.print();"),
            )
            .unwrap()
            .eval()
            .unwrap();
            evaluation.into_future::<()>().await.unwrap();
            let result: String = module.get("result").unwrap();
            assert_eq!(result, format!("hello {target}"));
        })
        .await
        .unwrap();
    }
}

#[test]
fn test_initializer_is_reusable_across_contexts() {
    use rquickjs::{Context, Runtime};

    let rt = Runtime::new().unwrap();
    let (loader, resolver, initializer) = ExtensionBuilder::new()
        .with_extension(PrinterExtension::new("john"))
        .build()
        .unwrap();
    rt.set_loader(resolver, loader);

    let first = Context::full(&rt).unwrap();
    first.with(|ctx| {
        initializer.init(&ctx).unwrap();
        let mut options = ctx.remove_userdata::<PrinterOptions>().unwrap().unwrap();
        options.target = "jane".to_string();
        ctx.store_userdata(*options).unwrap();
    });

    let second = Context::full(&rt).unwrap();
    second.with(|ctx| initializer.init(&ctx).unwrap());

    for (context, expected) in [(&first, "jane"), (&second, "john")] {
        context.with(|ctx| {
            assert_eq!(ctx.userdata::<PrinterOptions>().unwrap().target, expected);
            assert!(ctx.runtime_userdata::<PrinterOptions>().is_none());
            assert_eq!(
                ctx.eval::<String, _>("global_printer.print()").unwrap(),
                "hello john"
            );

            let (module, evaluation) = Module::declare(
                ctx.clone(),
                "test",
                r#"
                    import printer from "printer";
                    export const result = printer.print();
                "#,
            )
            .unwrap()
            .eval()
            .unwrap();
            evaluation.finish::<()>().unwrap();
            let result: String = module.get("result").unwrap();
            assert_eq!(result, format!("hello {expected}"));
        });
    }
}

#[test]
fn test_import_before_initialization_returns_a_javascript_error() {
    use rquickjs::{Context, Promise, Runtime};

    let rt = Runtime::new().unwrap();
    let (loader, resolver, _) = ExtensionBuilder::new()
        .with_extension(PrinterExtension::new("john"))
        .build()
        .unwrap();
    rt.set_loader(resolver, loader);
    let context = Context::full(&rt).unwrap();

    context.with(|ctx| {
        let import: Promise = ctx
            .eval(
                r#"
            import("printer").then(
                () => "unexpected success",
                error => error.toString()
            )
        "#,
            )
            .unwrap();
        let message: String = import.finish().unwrap();
        assert!(message.starts_with("ReferenceError:"), "{message}");
        assert!(message.contains("printer"), "{message}");
        assert!(message.contains("GlobalInitializer::init()"), "{message}");
    });
}

#[test]
fn test_initializer_is_reusable_after_failure() {
    use rquickjs::{Context, Error, Runtime};

    let rt = Runtime::new().unwrap();
    let (_, _, initializer) = ExtensionBuilder::new()
        .with_extension(PrinterExtension::new("john"))
        .build()
        .unwrap();
    let first = Context::full(&rt).unwrap();
    first.with(|ctx| {
        ctx.store_userdata(1_i32).unwrap();
        let guard = ctx.userdata::<i32>().unwrap();
        assert!(matches!(initializer.init(&ctx), Err(Error::UserData(_))));
        assert!(ctx.userdata::<PrinterOptions>().is_none());
        assert!(ctx.globals().contains_key("global_printer").unwrap());
        drop(guard);
    });

    let second = Context::full(&rt).unwrap();
    second.with(|ctx| {
        initializer.init(&ctx).unwrap();
        assert_eq!(ctx.userdata::<PrinterOptions>().unwrap().target, "john");
        assert_eq!(
            ctx.eval::<String, _>("global_printer.print()").unwrap(),
            "hello john"
        );
    });
}
