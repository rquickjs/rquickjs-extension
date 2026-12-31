mod module;

#[cfg(feature = "futures")]
pub(crate) use module::AsyncModuleDefWrapper;
pub(crate) use module::ModuleDefWrapper;
