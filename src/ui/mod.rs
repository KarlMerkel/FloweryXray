pub mod dashboard;
pub mod logs;
pub mod routing;
pub mod servers;
pub mod settings;
pub mod sidebar;
pub mod subscriptions;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Dashboard,
    Servers,
    Subscriptions,
    Routing,
    Logs,
    Settings,
}
