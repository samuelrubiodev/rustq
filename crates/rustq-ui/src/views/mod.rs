pub mod advanced;
pub mod create_vm;
pub mod dashboard;
pub mod display_menu;
pub mod display_toolbar;
pub mod downloads;
pub mod iso_picker;
pub mod network_logs;
pub mod resources;
pub mod settings;
pub mod sidebar;
pub mod storage_snapshots;
pub mod titlebar;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NavRoute {
    Dashboard,
    CreateVm,
    Resources,
    Downloads,
    Settings,
}
