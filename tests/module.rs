#[cfg(feature = "futures")]
use rquickjs::{AsyncContext, AsyncRuntime};
use rquickjs::{Context, Module as JsModule, Runtime};
use rquickjs_extension::{
    ContextInstallation, Extension, ExtensionBuilder, Installation, InstallationError, Module,
};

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
    fn id() -> &'static str {
        "printer-extension"
    }

    fn module() -> Option<&'static Module<PrinterOptions>> {
        Some(&Module {
            declare: |decl| {
                decl.declare("default")?;
                Ok(())
            },
            evaluate: |_ctx, exports, options| {
                exports.export("default", Printer::new(options.target.clone()))?;
                Ok(())
            },
            name: "printer",
        })
    }

    fn options(self) -> PrinterOptions {
        self.options
    }

    fn installation(_: &PrinterOptions) -> impl Installation<PrinterOptions> + 'static {
        ContextInstallation::new(|ctx, options: &PrinterOptions| {
            // On a fresh context, options are passed directly, not installed before setup.
            assert!(ctx.userdata::<PrinterOptions>().is_none());
            let globals = ctx.globals();
            globals.set("global_printer", Printer::new(options.target.clone()))?;
            Ok(())
        })
    }
}

#[cfg(feature = "futures")]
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
        let extensions = builder.build().unwrap();
        let mut owner = extensions.async_install(&rt).await.unwrap();
        let ctx = AsyncContext::full(&rt).await.unwrap();
        owner.init_context(&ctx).await.unwrap();

        ctx.async_with(async move |ctx| {
            assert_eq!(ctx.userdata::<PrinterOptions>().unwrap().target, target);
            assert!(ctx.runtime_userdata::<PrinterOptions>().is_none());
            assert_eq!(
                ctx.eval::<String, _>("global_printer.print()").unwrap(),
                format!("hello {target}")
            );

            let (module, evaluation) = JsModule::declare(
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
        owner.shutdown().await.unwrap();
    }
}

#[test]
fn test_installation_is_reusable_across_contexts() {
    let rt = Runtime::new().unwrap();
    let extensions = ExtensionBuilder::new()
        .with_extension(PrinterExtension::new("john"))
        .build()
        .unwrap();
    let mut owner = extensions.install(&rt).unwrap();

    let first = Context::full(&rt).unwrap();
    owner.init_context(&first).unwrap();
    first.with(|ctx| {
        let mut options = ctx.remove_userdata::<PrinterOptions>().unwrap().unwrap();
        options.target = "jane".to_string();
        ctx.store_userdata(*options).unwrap();
    });

    let second = Context::full(&rt).unwrap();
    owner.init_context(&second).unwrap();

    for (context, expected) in [(&first, "jane"), (&second, "john")] {
        context.with(|ctx| {
            assert_eq!(ctx.userdata::<PrinterOptions>().unwrap().target, expected);
            assert!(ctx.runtime_userdata::<PrinterOptions>().is_none());
            assert_eq!(
                ctx.eval::<String, _>("global_printer.print()").unwrap(),
                "hello john"
            );

            let (module, evaluation) = JsModule::declare(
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
    owner.shutdown().unwrap();
}

#[test]
fn test_import_before_initialization_returns_a_javascript_error() {
    use rquickjs::Promise;

    let rt = Runtime::new().unwrap();
    let extensions = ExtensionBuilder::new()
        .with_extension(PrinterExtension::new("john"))
        .build()
        .unwrap();
    let mut owner = extensions.install(&rt).unwrap();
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
        assert!(
            message.contains("call init_context() on the installed extensions"),
            "{message}"
        );
    });
    owner.shutdown().unwrap();
}

#[test]
fn test_installation_is_reusable_after_callback_failure() {
    use rquickjs::Error;

    struct FalliblePrinter;

    impl Extension<PrinterOptions> for FalliblePrinter {
        fn id() -> &'static str {
            PrinterExtension::id()
        }

        fn installation(_: &PrinterOptions) -> impl Installation<PrinterOptions> + 'static {
            ContextInstallation::new(|ctx, options: &PrinterOptions| {
                PrinterExtension::installation(options).init_context(ctx, options)?;
                let guard = ctx.userdata::<i32>();
                ctx.store_userdata(options.clone())?;
                drop(guard);
                Ok(())
            })
        }

        fn options(self) -> PrinterOptions {
            PrinterOptions {
                target: "john".to_string(),
            }
        }
    }

    let rt = Runtime::new().unwrap();
    let extensions = ExtensionBuilder::new()
        .with_extension(FalliblePrinter)
        .build()
        .unwrap();
    let mut owner = extensions.install(&rt).unwrap();
    let first = Context::full(&rt).unwrap();
    first.with(|ctx| ctx.store_userdata(1_i32).unwrap());
    assert!(matches!(
        owner.init_context(&first),
        Err(InstallationError::Lifecycle {
            extension_id: "printer-extension",
            operation: "init_context",
            source: Error::UserData(_),
        })
    ));
    first.with(|ctx| {
        assert!(ctx.userdata::<PrinterOptions>().is_none());
        assert!(ctx.globals().contains_key("global_printer").unwrap());
    });

    let second = Context::full(&rt).unwrap();
    owner.init_context(&second).unwrap();
    second.with(|ctx| {
        assert_eq!(ctx.userdata::<PrinterOptions>().unwrap().target, "john");
        assert_eq!(
            ctx.eval::<String, _>("global_printer.print()").unwrap(),
            "hello john"
        );
    });
    owner.shutdown().unwrap();
}
