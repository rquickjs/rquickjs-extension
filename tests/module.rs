#[cfg(feature = "futures")]
use rquickjs_extension::AsyncExtensions;

#[cfg(feature = "futures")]
use rquickjs::{AsyncContext, AsyncRuntime};
use rquickjs::{Context, Module as JsModule, Runtime};
use rquickjs_extension::{Extension, Extensions, LifecycleError, Module};

use self::common::{Printer, PrinterOptions};

mod common;

struct PrinterExtension;

impl Extension for PrinterExtension {
    type Options = PrinterOptions;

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

    fn setup_context(ctx: &rquickjs::Ctx<'_>, options: &PrinterOptions) -> rquickjs::Result<()> {
        // Options are passed directly, not installed before setup.
        assert!(ctx.userdata::<PrinterOptions>().is_none());
        ctx.globals()
            .set("global_printer", Printer::new(options.target.clone()))?;
        Ok(())
    }
}

#[cfg(feature = "futures")]
impl rquickjs_extension::AsyncExtension for PrinterExtension {
    type Options = PrinterOptions;

    fn id() -> &'static str {
        <Self as Extension>::id()
    }

    fn module() -> Option<&'static Module<PrinterOptions>> {
        <Self as Extension>::module()
    }

    async fn setup_context(
        ctx: &rquickjs::Ctx<'_>,
        options: &PrinterOptions,
    ) -> rquickjs::Result<()> {
        <Self as Extension>::setup_context(ctx, options)
    }
}

#[cfg(feature = "futures")]
#[tokio::test]
async fn test_extension() {
    for (name, target) in [("printer", "john"), ("custom_printer", "arnold")] {
        let rt = AsyncRuntime::new().unwrap();
        let options = PrinterOptions {
            target: target.into(),
        };
        let builder = AsyncExtensions::builder();
        let builder = if name == "printer" {
            builder.with_extension::<PrinterExtension>(options)
        } else {
            builder.with_extension_named::<PrinterExtension>(options, name)
        };
        let extensions = builder.build().unwrap();
        let mut owner = extensions.setup(&rt).await.unwrap();
        let ctx = AsyncContext::full(&rt).await.unwrap();
        owner.setup_context(&ctx).await.unwrap();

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
    let extensions = Extensions::builder()
        .with_extension::<PrinterExtension>(PrinterOptions {
            target: "john".into(),
        })
        .build()
        .unwrap();
    let mut owner = extensions.setup(&rt).unwrap();

    let first = Context::full(&rt).unwrap();
    owner.setup_context(&first).unwrap();
    first.with(|ctx| {
        let mut options = ctx.remove_userdata::<PrinterOptions>().unwrap().unwrap();
        options.target = "jane".to_string();
        ctx.store_userdata(*options).unwrap();
    });

    let second = Context::full(&rt).unwrap();
    owner.setup_context(&second).unwrap();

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
    let extensions = Extensions::builder()
        .with_extension::<PrinterExtension>(PrinterOptions {
            target: "john".into(),
        })
        .build()
        .unwrap();
    let mut owner = extensions.setup(&rt).unwrap();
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
            message.contains("call setup_context() on the installed extensions"),
            "{message}"
        );
    });
    owner.shutdown().unwrap();
}

#[test]
fn test_installation_is_reusable_after_callback_failure() {
    use rquickjs::Error;

    struct FalliblePrinter;

    impl Extension for FalliblePrinter {
        type Options = PrinterOptions;

        fn id() -> &'static str {
            <PrinterExtension as Extension>::id()
        }

        fn setup_context(
            ctx: &rquickjs::Ctx<'_>,
            options: &PrinterOptions,
        ) -> rquickjs::Result<()> {
            <PrinterExtension as Extension>::setup_context(ctx, options)?;
            let guard = ctx.userdata::<i32>();
            ctx.store_userdata(options.clone())?;
            drop(guard);
            Ok(())
        }
    }

    let rt = Runtime::new().unwrap();
    let extensions = Extensions::builder()
        .with_extension::<FalliblePrinter>(PrinterOptions {
            target: "john".into(),
        })
        .build()
        .unwrap();
    let mut owner = extensions.setup(&rt).unwrap();
    let first = Context::full(&rt).unwrap();
    first.with(|ctx| ctx.store_userdata(1_i32).unwrap());
    assert!(matches!(
        owner.setup_context(&first),
        Err(LifecycleError::Lifecycle {
            extension_id: "printer-extension",
            operation: "setup_context",
            source: Error::UserData(_),
        })
    ));
    first.with(|ctx| {
        assert!(ctx.userdata::<PrinterOptions>().is_none());
        assert!(ctx.globals().contains_key("global_printer").unwrap());
    });

    let second = Context::full(&rt).unwrap();
    owner.setup_context(&second).unwrap();
    second.with(|ctx| {
        assert_eq!(ctx.userdata::<PrinterOptions>().unwrap().target, "john");
        assert_eq!(
            ctx.eval::<String, _>("global_printer.print()").unwrap(),
            "hello john"
        );
    });
    owner.shutdown().unwrap();
}
