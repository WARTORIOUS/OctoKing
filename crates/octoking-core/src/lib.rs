pub mod cli;
pub mod ipc;
pub mod module;
pub mod platform;
pub mod services;

pub use cli::CliArgs;
pub use ipc::{start_listener, try_forward, IpcRequest, IpcServerHandle};
pub use module::{
    IconId, ModuleCategory, ModuleCommand, ModuleDescriptor, ModuleMeta, ModuleRegistry,
    NotifyLevel, OctoModule,
};
pub use services::{ClipboardService, ServiceContext, SettingsStore};
