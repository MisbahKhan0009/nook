//! Display-oriented data for the side panel. `None` renders as `–`; nothing is invented.

#[derive(Clone, Debug, Default)]
pub struct ContextView {
    pub used: u64,
    pub size: u64,
    pub pct: f64,
    /// sys, files, chat token estimates.
    pub split: Option<(u64, u64, u64)>,
    pub compact_pct: u32,
}

#[derive(Clone, Debug, Default)]
pub struct LimitView {
    /// `5-hour` or `weekly`.
    pub label: String,
    pub used_pct: f64,
    pub pace_pct: Option<f64>,
    /// e.g. `resets 22:00`.
    pub reset_label: String,
    pub pace_text: Option<String>,
    pub over: bool,
    pub est: bool,
}

#[derive(Clone, Debug, Default)]
pub struct BurnView {
    /// Tokens per 15 minutes, oldest first (20 buckets).
    pub buckets: Vec<u64>,
    /// e.g. `17:00`.
    pub start_label: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TodoStatus {
    Done,
    Active,
    #[default]
    Pending,
}

#[derive(Clone, Debug, Default)]
pub struct TodoView {
    pub text: String,
    pub status: TodoStatus,
}

#[derive(Clone, Debug, Default)]
pub struct GitFileView {
    pub status: char,
    pub path: String,
    pub added: Option<u32>,
    pub removed: Option<u32>,
}

#[derive(Clone, Debug, Default)]
pub struct GitView {
    pub branch: String,
    pub ahead: u32,
    pub behind: u32,
    pub files: Vec<GitFileView>,
}

#[derive(Clone, Debug, Default)]
pub struct McpView {
    pub name: String,
    pub ok: bool,
}

#[derive(Clone, Debug, Default)]
pub struct SidePanelModel {
    pub context: Option<ContextView>,
    pub tokens_in: Option<u64>,
    pub tokens_out: Option<u64>,
    pub cost_usd: Option<f64>,
    pub five_hour: Option<LimitView>,
    pub weekly: Option<LimitView>,
    pub burn: Option<BurnView>,
    pub todos: Option<Vec<TodoView>>,
    pub git: Option<GitView>,
    /// Shown when `git` is `None`.
    pub git_branch: Option<String>,
    pub mcp: Option<Vec<McpView>>,
    pub hooks_ok: Option<u32>,
    pub hooks_failed: u32,
    /// e.g. `PostToolUse · prettier: exit 2 · 20:09`.
    pub hook_failure: Option<String>,
}
