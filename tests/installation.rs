use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    Arc, Mutex,
};

use rquickjs::{runtime::PromiseHook, Context, Ctx, Error, JsLifetime, Result, Runtime};
use rquickjs_extension::{Extension, ExtensionBuilder, Installation, InstallationError};

#[derive(Clone, Default, JsLifetime)]
struct Options {
    events: Arc<Mutex<Vec<String>>>,
    drops: Arc<AtomicUsize>,
    hook_calls: Arc<AtomicUsize>,
    cleanup_fails: Arc<AtomicBool>,
    setup_fails: bool,
    init_fails: bool,
    requires_async: bool,
    hook: bool,
}

struct Probe<const N: usize>(Options);

impl<const N: usize> Extension<Options> for Probe<N> {
    fn id() -> &'static str {
        ["a", "b", "c"][N]
    }

    fn options(self) -> Options {
        self.0
    }

    fn installation(options: &Options) -> impl Installation<Options> + 'static {
        let state = Self(options.clone());
        state.record("factory");
        state
    }
}

impl<const N: usize> Probe<N> {
    fn record(&self, operation: &str) {
        self.0
            .events
            .lock()
            .unwrap()
            .push(format!("{}:{operation}", Self::id()));
    }
}

#[derive(JsLifetime)]
struct DropMarker(Arc<AtomicUsize>);

impl Drop for DropMarker {
    fn drop(&mut self) {
        self.0.fetch_add(1, SeqCst);
    }
}

impl<const N: usize> Installation<Options> for Probe<N> {
    fn requires_async(&self) -> bool {
        self.0.requires_async
    }

    fn setup(&mut self) -> Result<()> {
        self.record("setup");
        if self.0.setup_fails {
            Err(Error::Unknown)
        } else {
            Ok(())
        }
    }

    fn init_context(&self, ctx: &Ctx<'_>, options: &Options) -> Result<()> {
        let name: String = ctx.globals().get("name")?;
        self.record(&format!("init:{name}"));
        assert!(ctx.userdata::<Options>().is_none() || N > 0);
        if N == 0 {
            ctx.store_userdata(DropMarker(options.drops.clone()))?;
        }
        if self.0.init_fails {
            Err(Error::Unknown)
        } else {
            Ok(())
        }
    }

    fn shutdown_context(&self, ctx: &Ctx<'_>) -> Result<()> {
        let name: String = ctx.globals().get("name")?;
        self.record(&format!("context_shutdown:{name}"));
        assert!(ctx.userdata::<DropMarker>().is_some());
        if self.0.cleanup_fails.load(SeqCst) {
            Err(Error::Unknown)
        } else {
            Ok(())
        }
    }

    fn shutdown(&mut self) -> Result<()> {
        self.record("shutdown");
        if self.0.cleanup_fails.load(SeqCst) {
            Err(Error::Unknown)
        } else {
            Ok(())
        }
    }

    fn promise_hook(&mut self) -> Option<PromiseHook> {
        self.record("hook");
        self.0
            .hook
            .then(|| counting_hook(self.0.hook_calls.clone()))
    }
}

fn counting_hook(calls: Arc<AtomicUsize>) -> PromiseHook {
    Box::new(move |_, _, _, _| {
        calls.fetch_add(1, SeqCst);
    })
}

fn context(runtime: &Runtime, name: &str) -> Context {
    let context = Context::full(runtime).unwrap();
    context.with(|ctx| ctx.globals().set("name", name).unwrap());
    context
}

fn promise(context: &Context) {
    context.with(|ctx| ctx.eval::<(), _>("void Promise.resolve(1)").unwrap());
}

fn take_events(options: &Options) -> Vec<String> {
    std::mem::take(&mut *options.events.lock().unwrap())
}

#[test]
fn deferred_setup_multiple_contexts_and_reverse_teardown() {
    let options = Options::default();
    let definitions = ExtensionBuilder::new()
        .with_extension(Probe::<0>(options.clone()))
        .with_extension(Probe::<1>(options.clone()))
        .build()
        .unwrap();
    assert!(take_events(&options).is_empty());

    let runtime = Runtime::new().unwrap();
    let mut owner = definitions.install(&runtime).unwrap();
    assert_eq!(
        take_events(&options),
        [
            "a:factory",
            "b:factory",
            "a:hook",
            "b:hook",
            "a:setup",
            "b:setup"
        ]
    );
    for name in ["first", "second"] {
        let context = context(&runtime, name);
        owner.init_context(&context).unwrap();
        context.with(|ctx| assert!(ctx.userdata::<Options>().is_some()));
        // Only the owner's clone survives this iteration.
    }
    assert_eq!(options.drops.load(SeqCst), 0);
    assert_eq!(
        take_events(&options),
        [
            "a:init:first",
            "b:init:first",
            "a:init:second",
            "b:init:second"
        ]
    );
    owner.shutdown().unwrap();
    assert_eq!(
        take_events(&options),
        [
            "b:context_shutdown:second",
            "a:context_shutdown:second",
            "b:context_shutdown:first",
            "a:context_shutdown:first",
            "b:shutdown",
            "a:shutdown",
        ]
    );
    assert_eq!(options.drops.load(SeqCst), 2);
    owner.shutdown().unwrap();
    assert!(take_events(&options).is_empty());
}

#[test]
fn rejects_wrong_runtime_repeated_context_and_closed_owner() {
    let options = Options::default();
    let runtime = Runtime::new().unwrap();
    let other = Runtime::new().unwrap();
    let mut owner = ExtensionBuilder::new()
        .with_extension(Probe::<0>(options.clone()))
        .build()
        .unwrap()
        .install(&runtime)
        .unwrap();
    let foreign = context(&other, "foreign");
    assert!(matches!(
        owner.init_context(&foreign),
        Err(InstallationError::WrongRuntime)
    ));
    let local = context(&runtime, "local");
    owner.init_context(&local).unwrap();
    assert!(matches!(
        owner.init_context(&local),
        Err(InstallationError::ContextAlreadyInitialized)
    ));
    assert_eq!(
        take_events(&options),
        ["a:factory", "a:hook", "a:setup", "a:init:local"]
    );
    owner.shutdown().unwrap();
    let fresh = context(&runtime, "fresh");
    assert!(matches!(
        owner.init_context(&fresh),
        Err(InstallationError::Closed)
    ));
    owner.shutdown().unwrap();
    assert_eq!(
        take_events(&options),
        ["a:context_shutdown:local", "a:shutdown"]
    );
}

#[test]
fn setup_failure_rolls_back_only_attempted_extensions_in_reverse() {
    let options = Options::default();
    let runtime = Runtime::new().unwrap();
    let result = ExtensionBuilder::new()
        .with_extension(Probe::<0>(options.clone()))
        .with_extension(Probe::<1>(Options {
            setup_fails: true,
            ..options.clone()
        }))
        .with_extension(Probe::<2>(options.clone()))
        .build()
        .unwrap()
        .install(&runtime);
    assert!(matches!(
        result,
        Err(InstallationError::Lifecycle {
            extension_id: "b",
            operation: "setup",
            ..
        })
    ));
    assert_eq!(
        take_events(&options),
        [
            "a:factory",
            "b:factory",
            "c:factory",
            "a:hook",
            "b:hook",
            "c:hook",
            "a:setup",
            "b:setup",
            "b:shutdown",
            "a:shutdown",
        ]
    );
}

#[test]
fn failed_context_is_retained_and_cleanup_errors_are_aggregated_and_retryable() {
    let options = Options::default();
    let failing = Options {
        init_fails: true,
        cleanup_fails: Arc::new(AtomicBool::new(true)),
        ..options.clone()
    };
    let runtime = Runtime::new().unwrap();
    let mut owner = ExtensionBuilder::new()
        .with_extension(Probe::<0>(options.clone()))
        .with_extension(Probe::<1>(failing.clone()))
        .with_extension(Probe::<2>(options.clone()))
        .build()
        .unwrap()
        .install(&runtime)
        .unwrap();
    let failed = context(&runtime, "failed");
    assert!(matches!(
        owner.init_context(&failed),
        Err(InstallationError::Lifecycle {
            extension_id: "b",
            operation: "init_context",
            ..
        })
    ));
    assert!(matches!(
        owner.init_context(&failed),
        Err(InstallationError::ContextAlreadyInitialized)
    ));
    drop(failed);
    take_events(&options);

    let error = owner.shutdown().unwrap_err();
    let InstallationError::Multiple(errors) = error else {
        panic!("expected aggregated cleanup errors: {error:?}")
    };
    assert_eq!(errors.len(), 2);
    for (error, expected) in errors.iter().zip(["shutdown_context", "shutdown"]) {
        assert!(
            matches!(error, InstallationError::Lifecycle { extension_id: "b", operation, .. } if *operation == expected)
        );
    }
    let cleanup = [
        "b:context_shutdown:failed",
        "a:context_shutdown:failed",
        "c:shutdown",
        "b:shutdown",
        "a:shutdown",
    ];
    assert_eq!(take_events(&options), cleanup);
    assert_eq!(options.drops.load(SeqCst), 0);
    let fresh = context(&runtime, "fresh");
    assert!(matches!(
        owner.init_context(&fresh),
        Err(InstallationError::Closing)
    ));
    failing.cleanup_fails.store(false, SeqCst);
    owner.shutdown().unwrap();
    assert_eq!(take_events(&options), cleanup);
    assert_eq!(options.drops.load(SeqCst), 1);
    owner.shutdown().unwrap();
    assert!(take_events(&options).is_empty());
}

#[test]
fn preflight_rejects_async_and_hook_conflicts_without_setup_or_replacing_host_hook() {
    let runtime = Runtime::new().unwrap();
    let host_calls = Arc::new(AtomicUsize::new(0));
    runtime.set_promise_hook(Some(counting_hook(host_calls.clone())));
    let context = context(&runtime, "host");
    let options = Options::default();
    let result = ExtensionBuilder::new()
        .with_extension(Probe::<0>(options.clone()))
        .with_extension(Probe::<1>(Options {
            requires_async: true,
            ..options.clone()
        }))
        .build()
        .unwrap()
        .install(&runtime);
    assert!(matches!(
        result,
        Err(InstallationError::AsyncRequired { extension_id: "b" })
    ));
    assert_eq!(take_events(&options), ["a:factory", "b:factory"]);
    promise(&context);
    let before = host_calls.load(SeqCst);
    assert!(before > 0);

    let hooked = Options {
        hook: true,
        ..options.clone()
    };
    let result = ExtensionBuilder::new()
        .with_extension(Probe::<0>(hooked.clone()))
        .with_extension(Probe::<1>(hooked))
        .build()
        .unwrap()
        .install(&runtime);
    assert!(matches!(
        result,
        Err(InstallationError::HookConflict {
            first: "a",
            second: "b"
        })
    ));
    assert_eq!(
        take_events(&options),
        ["a:factory", "b:factory", "a:hook", "b:hook"]
    );
    promise(&context);
    assert!(host_calls.load(SeqCst) > before);
    assert_eq!(options.hook_calls.load(SeqCst), 0);

    let mut owner = ExtensionBuilder::new()
        .with_extension(Probe::<0>(options))
        .build()
        .unwrap()
        .install(&runtime)
        .unwrap();
    owner.shutdown().unwrap();
    let before = host_calls.load(SeqCst);
    promise(&context);
    assert!(
        host_calls.load(SeqCst) > before,
        "a hookless owner must leave the host hook alone"
    );
}

#[test]
fn promise_hook_is_taken_once_and_removed_only_after_successful_shutdown() {
    let options = Options {
        hook: true,
        ..Options::default()
    };
    let runtime = Runtime::new().unwrap();
    let mut owner = ExtensionBuilder::new()
        .with_extension(Probe::<0>(options.clone()))
        .build()
        .unwrap()
        .install(&runtime)
        .unwrap();
    assert_eq!(take_events(&options), ["a:factory", "a:hook", "a:setup"]);
    let first = context(&runtime, "first");
    let second = context(&runtime, "second");
    // Hooks must tolerate contexts before init_context has run.
    promise(&first);
    assert!(options.hook_calls.load(SeqCst) > 0);
    owner.init_context(&first).unwrap();
    owner.init_context(&second).unwrap();
    options.cleanup_fails.store(true, SeqCst);
    assert!(owner.shutdown().is_err());
    let before = options.hook_calls.load(SeqCst);
    promise(&second);
    assert!(options.hook_calls.load(SeqCst) > before);
    options.cleanup_fails.store(false, SeqCst);
    owner.shutdown().unwrap();
    let before = options.hook_calls.load(SeqCst);
    promise(&first);
    assert_eq!(options.hook_calls.load(SeqCst), before);
    // Idempotent shutdown must not remove a subsequently installed host hook.
    let host_calls = Arc::new(AtomicUsize::new(0));
    runtime.set_promise_hook(Some(counting_hook(host_calls.clone())));
    owner.shutdown().unwrap();
    promise(&first);
    assert!(host_calls.load(SeqCst) > 0);
    assert!(!take_events(&options).iter().any(|event| event == "a:hook"));
}

#[cfg(feature = "futures")]
mod asynchronous {
    use super::*;
    use rquickjs::{AsyncContext, AsyncRuntime};
    use tokio::{
        sync::oneshot,
        time::{timeout, Duration},
    };

    #[derive(Clone, Default, JsLifetime)]
    struct WorkerOptions(Arc<Mutex<Vec<&'static str>>>);

    struct Worker(WorkerOptions);
    struct WorkerState {
        events: WorkerOptions,
        cancel: Mutex<Option<oneshot::Sender<()>>>,
        done: Option<oneshot::Receiver<()>>,
        started: Mutex<Option<(oneshot::Receiver<()>, oneshot::Sender<()>)>>,
    }

    impl Extension<WorkerOptions> for Worker {
        fn id() -> &'static str {
            "worker"
        }
        fn options(self) -> WorkerOptions {
            self.0
        }
        fn installation(options: &WorkerOptions) -> impl Installation<WorkerOptions> + 'static {
            let (cancel, cancelled) = oneshot::channel();
            let (complete, done) = oneshot::channel();
            WorkerState {
                events: options.clone(),
                cancel: Mutex::new(Some(cancel)),
                done: Some(done),
                started: Mutex::new(Some((cancelled, complete))),
            }
        }
    }

    impl Installation<WorkerOptions> for WorkerState {
        fn requires_async(&self) -> bool {
            true
        }
        fn setup(&mut self) -> Result<()> {
            panic!("async_setup must be used")
        }
        fn shutdown(&mut self) -> Result<()> {
            panic!("async_shutdown must be used")
        }

        async fn async_setup(&mut self) -> Result<()> {
            tokio::task::yield_now().await;
            self.events.0.lock().unwrap().push("async_setup");
            Ok(())
        }

        fn init_context(&self, ctx: &Ctx<'_>, _: &WorkerOptions) -> Result<()> {
            let (cancelled, complete) = self.started.lock().unwrap().take().unwrap();
            let events = self.events.clone();
            ctx.spawn(async move {
                cancelled.await.unwrap();
                events.0.lock().unwrap().push("worker_done");
                complete.send(()).unwrap();
            });
            Ok(())
        }

        fn shutdown_context(&self, _: &Ctx<'_>) -> Result<()> {
            self.events.0.lock().unwrap().push("cancel");
            self.cancel
                .lock()
                .unwrap()
                .take()
                .unwrap()
                .send(())
                .unwrap();
            Ok(())
        }

        async fn async_shutdown(&mut self) -> Result<()> {
            self.done.take().unwrap().await.unwrap();
            self.events.0.lock().unwrap().push("async_shutdown");
            Ok(())
        }
    }

    #[tokio::test]
    async fn async_setup_failure_preserves_primary_error_and_reverse_rollback_errors() {
        let options = Options::default();
        let runtime = AsyncRuntime::new().unwrap();
        let result = ExtensionBuilder::new()
            .with_extension(Probe::<0>(options.clone()))
            .with_extension(Probe::<1>(Options {
                setup_fails: true,
                cleanup_fails: Arc::new(AtomicBool::new(true)),
                ..options.clone()
            }))
            .with_extension(Probe::<2>(options.clone()))
            .build()
            .unwrap()
            .async_install(&runtime)
            .await;
        let Err(InstallationError::Multiple(errors)) = result else {
            panic!("expected primary setup and rollback errors");
        };
        assert_eq!(errors.len(), 2);
        for (error, expected) in errors.iter().zip(["async_setup", "async_shutdown"]) {
            assert!(matches!(
                error,
                InstallationError::Lifecycle {
                    extension_id: "b",
                    operation,
                    source: Error::Unknown,
                } if *operation == expected
            ));
        }
        assert_eq!(
            take_events(&options),
            [
                "a:factory",
                "b:factory",
                "c:factory",
                "a:hook",
                "b:hook",
                "c:hook",
                "a:setup",
                "b:setup",
                "b:shutdown",
                "a:shutdown",
            ]
        );
    }

    #[tokio::test]
    async fn async_shutdown_drives_spawned_work_and_sync_defaults_also_work() {
        timeout(Duration::from_secs(5), async {
            let runtime = AsyncRuntime::new().unwrap();
            let events = WorkerOptions::default();
            let sync = Options::default();
            let mut owner = ExtensionBuilder::new()
                .with_extension(Probe::<0>(sync.clone()))
                .with_extension(Worker(events.clone()))
                .build()
                .unwrap()
                .async_install(&runtime)
                .await
                .unwrap();
            assert_eq!(*events.0.lock().unwrap(), ["async_setup"]);
            assert_eq!(take_events(&sync), ["a:factory", "a:hook", "a:setup"]);
            let context = AsyncContext::full(&runtime).await.unwrap();
            context
                .with(|ctx| {
                    ctx.globals().set("name", "async").unwrap();
                    ctx.spawn(std::future::pending::<()>());
                })
                .await;
            owner.init_context(&context).await.unwrap();
            assert!(matches!(
                owner.init_context(&context).await,
                Err(InstallationError::ContextAlreadyInitialized)
            ));
            drop(context);
            assert_eq!(sync.drops.load(SeqCst), 0);
            owner.shutdown().await.unwrap();
            assert!(
                runtime.is_job_pending().await,
                "unrelated work must remain pending"
            );
            assert_eq!(
                *events.0.lock().unwrap(),
                ["async_setup", "cancel", "worker_done", "async_shutdown"]
            );
            assert_eq!(
                take_events(&sync),
                ["a:init:async", "a:context_shutdown:async", "a:shutdown"]
            );
            assert_eq!(sync.drops.load(SeqCst), 1);
            owner.shutdown().await.unwrap();
            assert!(take_events(&sync).is_empty());
        })
        .await
        .expect("shutdown must drive the context's cancellation future");
    }
}
