use rquickjs::{CatchResultExt, Context, Runtime};
use rquickjs_extension::{
    globals_only, ContextInstallation, Extension, ExtensionBuilder, Installation,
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

    fn options(self) -> PrinterOptions {
        self.options
    }

    fn installation(_: &PrinterOptions) -> impl Installation<PrinterOptions> + 'static {
        ContextInstallation::new(|ctx, options: &PrinterOptions| {
            let globals = ctx.globals();
            assert!(ctx.userdata::<PrinterOptions>().is_none());
            globals.set("global_printer", Printer::new(options.target.clone()))?;
            Ok(())
        })
    }
}

struct PrinterExtension2;
globals_only!(PrinterExtension2, "printer-global", |globals| {
    globals.set("global_printer", Printer::new("emile".to_string()))?;
    Ok(())
});

#[test]
fn test_global() {
    let rt = Runtime::new().unwrap();
    let extensions = ExtensionBuilder::new()
        .with_extension(PrinterExtension::new("world"))
        .build()
        .unwrap();
    let mut owner = extensions.install(&rt).unwrap();
    let context = Context::full(&rt).unwrap();
    owner.init_context(&context).unwrap();

    context.with(|ctx| {
        let result = ctx
            .eval::<String, _>("global_printer.print()")
            .catch(&ctx)
            .unwrap();
        assert_eq!(result, "hello world");
    });
    owner.shutdown().unwrap();
}

#[test]
fn test_global_macro() {
    let rt = Runtime::new().unwrap();
    let extensions = ExtensionBuilder::new()
        .with_extension(PrinterExtension2)
        .build()
        .unwrap();
    let mut owner = extensions.install(&rt).unwrap();
    let first = Context::full(&rt).unwrap();
    let second = Context::full(&rt).unwrap();

    for context in [&first, &second] {
        owner.init_context(context).unwrap();
        context.with(|ctx| {
            let result: String = ctx.eval("global_printer.print()").catch(&ctx).unwrap();
            assert_eq!(result, "hello emile");
        });
    }
    owner.shutdown().unwrap();
}
