use dioxus_ink::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Provider {
    Claude,
    Codex,
    Antigravity,
}

impl Provider {
    pub(crate) const ALL: [Self; 3] = [Self::Claude, Self::Codex, Self::Antigravity];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "Codex",
            Self::Antigravity => "Antigravity",
        }
    }

    pub(crate) fn next(self) -> Self {
        match self {
            Self::Claude => Self::Codex,
            Self::Codex => Self::Antigravity,
            Self::Antigravity => Self::Claude,
        }
    }

    pub(crate) fn models(self) -> &'static [(&'static str, &'static str, &'static str)] {
        match self {
            Self::Claude => &[
                (
                    "claude-opus-4-6",
                    "Claude Opus 4.6",
                    "Most capable · 200k context",
                ),
                (
                    "claude-sonnet-4-6",
                    "Claude Sonnet 4.6",
                    "Fast everyday coding · lower cost",
                ),
                (
                    "claude-haiku-4-5",
                    "Claude Haiku 4.5",
                    "Quick edits and search",
                ),
            ],
            Self::Codex => &[
                (
                    "gpt-5.3-codex",
                    "GPT-5.3 Codex",
                    "Parallel threads · native steering",
                ),
                (
                    "gpt-5.3-mini",
                    "GPT-5.3 Mini",
                    "Fast background tasks & search",
                ),
                ("o4-mini", "o4-mini", "Focused reasoning & diff review"),
            ],
            Self::Antigravity => &[
                (
                    "gemini-3-pro",
                    "Gemini 3 Pro",
                    "Multimodal · large workspace context",
                ),
                (
                    "gemini-3-flash",
                    "Gemini 3 Flash",
                    "Low-latency edits & streaming",
                ),
                (
                    "gemini-3-flash-lite",
                    "Gemini 3 Flash Lite",
                    "High-volume sweeps & checks",
                ),
            ],
        }
    }

    pub(crate) fn capabilities(self) -> &'static [(bool, &'static str)] {
        match self {
            Self::Claude => &[
                (true, "live steering"),
                (true, "file rewind"),
                (true, "background tasks"),
                (false, "parallel threads (Codex only)"),
            ],
            Self::Codex => &[
                (true, "live steering"),
                (true, "file rewind"),
                (true, "background tasks"),
                (true, "parallel threads"),
            ],
            Self::Antigravity => &[
                (true, "live steering"),
                (true, "file rewind"),
                (true, "multimodal"),
                (false, "parallel threads (Codex only)"),
            ],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Effort {
    Low,
    Medium,
    High,
    Max,
}

impl Effort {
    pub(crate) const ALL: [Self; 4] = [Self::Low, Self::Medium, Self::High, Self::Max];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Max => "max",
        }
    }

    pub(crate) fn step(self, delta: isize) -> Self {
        let idx = Self::ALL.iter().position(|&e| e == self).unwrap_or(2) as isize;
        let next = (idx + delta).clamp(0, (Self::ALL.len() - 1) as isize) as usize;
        Self::ALL[next]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum RewindScope {
    FilesAndChat,
    FilesOnly,
    ChatOnly,
}

impl RewindScope {
    pub(crate) fn next(self) -> Self {
        match self {
            Self::FilesAndChat => Self::FilesOnly,
            Self::FilesOnly => Self::ChatOnly,
            Self::ChatOnly => Self::FilesAndChat,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::FilesAndChat => "Files & conversation",
            Self::FilesOnly => "Files only",
            Self::ChatOnly => "Conversation only",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct CheckpointItem {
    pub(crate) time: &'static str,
    pub(crate) label: &'static str,
    pub(crate) hint: &'static str,
    pub(crate) oid: &'static str,
    pub(crate) files: &'static [(&'static str, &'static str, &'static str)],
}

pub(crate) const CHECKPOINTS: &[CheckpointItem] = &[
    CheckpointItem {
        time: "21:18",
        label: "Refactor the guardian risk classifier…",
        hint: "current · 3 files changed",
        oid: "a91f4c2",
        files: &[("M", "src/agent_runtime/guardian.gleam", "(working tree)")],
    },
    CheckpointItem {
        time: "21:12",
        label: "Add unit tests for session policy precedence",
        hint: "clean · +42 -8 to undo",
        oid: "7b3d90e",
        files: &[
            ("M", "src/agent_runtime/guardian.gleam", "(-42 +8)"),
            (
                "D",
                "src/agent_runtime/tmp_probe.gleam",
                "(will be removed)",
            ),
            ("M", "test/guardian_test.gleam", "(restore passing tests)"),
        ],
    },
    CheckpointItem {
        time: "21:04",
        label: "Wire network approval policy amendments",
        hint: "5 files changed",
        oid: "3e09bc7",
        files: &[
            ("M", "src/agent_runtime/policy.gleam", "(-64 +12)"),
            ("M", "src/agent_runtime/guardian.gleam", "(-55 +4)"),
            ("D", "test/policy_amendment_test.gleam", "(will be removed)"),
        ],
    },
    CheckpointItem {
        time: "20:51",
        label: "Session start",
        hint: "clean working tree",
        oid: "1c7f410",
        files: &[("M", "8 files across src/ and test/", "(restore clean HEAD)")],
    },
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TaskStatus {
    Running,
    Exited(i32),
    Stopped,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct BackgroundTask {
    pub(crate) name: String,
    pub(crate) cwd: String,
    pub(crate) status: TaskStatus,
    pub(crate) elapsed: String,
    pub(crate) output: Vec<(bool, String)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum McpState {
    Connected,
    NeedsAuth,
    Disabled,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct McpServer {
    pub(crate) name: String,
    pub(crate) transport: &'static str,
    pub(crate) endpoint: String,
    pub(crate) state: McpState,
    pub(crate) detail: String,
    pub(crate) auth_url: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct PolicyRuleItem {
    pub(crate) allow: bool,
    pub(crate) scope: &'static str,
    pub(crate) target: String,
    pub(crate) locked: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct ActiveSessionRow {
    pub(crate) title: String,
    pub(crate) harness: &'static str,
    pub(crate) status: String,
    pub(crate) repo: &'static str,
    pub(crate) disconnected: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct SavedSessionRow {
    pub(crate) title: &'static str,
    pub(crate) harness: &'static str,
    pub(crate) repo: &'static str,
    pub(crate) branch: &'static str,
    pub(crate) msgs: usize,
    pub(crate) age: &'static str,
    pub(crate) matches: &'static [(&'static str, &'static str)],
}

pub(crate) const SAVED_SESSIONS: &[SavedSessionRow] = &[
    SavedSessionRow {
        title: "Handle expired ACP auth tokens gracefully",
        harness: "Antigravity",
        repo: "agent-runtime-gleam",
        branch: "feat/acp-auth",
        msgs: 34,
        age: "18m ago",
        matches: &[
            (
                "#14 assistant:",
                "…JSON-RPC -32000 prompts for re-auth before retrying…",
            ),
            (
                "#21 tool:     ",
                "…test acp_driver::classifies_auth_required ok…",
            ),
        ],
    },
    SavedSessionRow {
        title: "Linear MCP OAuth setup & team picker",
        harness: "Claude",
        repo: "bokstav",
        branch: "feat/mcp-oauth",
        msgs: 28,
        age: "2h ago",
        matches: &[(
            "#09 assistant:",
            "…opened OAuth browser sign-in for Linear workspace…",
        )],
    },
    SavedSessionRow {
        title: "Guardian network approval rules",
        harness: "Claude",
        repo: "agent-runtime-gleam",
        branch: "feat/guardian",
        msgs: 62,
        age: "5h ago",
        matches: &[(
            "#31 assistant:",
            "…added session allowlist for api.github.com:443…",
        )],
    },
    SavedSessionRow {
        title: "Multi-thread subagent test runner",
        harness: "Codex",
        repo: "dioxus-tui",
        branch: "main",
        msgs: 48,
        age: "1d ago",
        matches: &[(
            "#18 tool:     ",
            "…spawned test-runner subagent across normalizers…",
        )],
    },
];

pub(crate) const Q1_OPTIONS: &[(&str, &str)] = &[
    (
        "Rewind edited files",
        "Restore working tree via git snapshot",
    ),
    (
        "Also rewind conversation",
        "Truncate chat history back to that turn",
    ),
    (
        "Keep a backup branch first",
        "Save discarded edits before restoring",
    ),
    ("Other (type your own answer…)", "Tab to type"),
];

pub(crate) const Q2_OPTIONS: &[(&str, &str)] = &[
    ("Before every turn", "Safe baseline before edits begin"),
    (
        "Before & after every turn",
        "Full granularity for multi-step runs",
    ),
    (
        "Manual snapshots only",
        "Create checkpoints only on /rewind save",
    ),
];

#[derive(Clone, PartialEq)]
pub(crate) struct RuntimeUiState {
    pub(crate) provider: Provider,
    pub(crate) model_idx: usize,
    pub(crate) effort: Effort,
    pub(crate) budget_cap_usd: f64,
    pub(crate) spent_usd: f64,
    pub(crate) turns_used: usize,
    pub(crate) turns_cap: usize,

    pub(crate) question_step: usize,
    pub(crate) question_cursor: usize,
    pub(crate) q1_checked: [bool; 4],
    pub(crate) q2_choice: usize,

    pub(crate) net_selected: usize,
    pub(crate) net_write_to_repo: bool,

    pub(crate) plan_visible: bool,
    pub(crate) subagent_running: bool,
    pub(crate) subagent_passed: usize,
    pub(crate) subagent_notes: Vec<String>,

    pub(crate) rewind_selected: usize,
    pub(crate) rewind_scope: RewindScope,

    pub(crate) resume_query: String,
    pub(crate) resume_selected: usize,
    pub(crate) active_sessions: Vec<ActiveSessionRow>,

    pub(crate) task_selected: usize,
    pub(crate) tasks: Vec<BackgroundTask>,

    pub(crate) mcp_selected: usize,
    pub(crate) mcp_action: usize,
    pub(crate) mcp_servers: Vec<McpServer>,

    pub(crate) rule_selected: usize,
    pub(crate) rules: Vec<PolicyRuleItem>,
}

impl Default for RuntimeUiState {
    fn default() -> Self {
        Self {
            provider: Provider::Claude,
            model_idx: 0,
            effort: Effort::High,
            budget_cap_usd: 5.00,
            spent_usd: 4.45,
            turns_used: 18,
            turns_cap: 40,

            question_step: 0,
            question_cursor: 0,
            q1_checked: [true, true, false, false],
            q2_choice: 0,

            net_selected: 0,
            net_write_to_repo: false,

            plan_visible: true,
            subagent_running: true,
            subagent_passed: 42,
            subagent_notes: Vec::new(),

            rewind_selected: 1,
            rewind_scope: RewindScope::FilesAndChat,

            resume_query: "auth".to_owned(),
            resume_selected: 0,
            active_sessions: vec![
                ActiveSessionRow {
                    title: "Wire Esc cancellation in TUI composer".to_owned(),
                    harness: "Claude · Opus",
                    status: "streaming…".to_owned(),
                    repo: "bokstav",
                    disconnected: false,
                },
                ActiveSessionRow {
                    title: "Inline MathML & Sixel median-cut palette".to_owned(),
                    harness: "Codex · 5.3",
                    status: "2 bg tasks".to_owned(),
                    repo: "markdawn",
                    disconnected: false,
                },
                ActiveSessionRow {
                    title: "Fix ACP driver reconnect backoff".to_owned(),
                    harness: "Codex · 5.3",
                    status: "disconnected".to_owned(),
                    repo: "agent-runtime",
                    disconnected: true,
                },
            ],

            task_selected: 0,
            tasks: vec![
                BackgroundTask {
                    name: "gleam test --watch".to_owned(),
                    cwd: "~/git/necessary/agent-runtime-gleam".to_owned(),
                    status: TaskStatus::Running,
                    elapsed: "1m 14s".to_owned(),
                    output: vec![
                        (false, "Compiling agent_runtime v0.1.0".to_owned()),
                        (
                            true,
                            "✓ checkpoint_test.git_shadow_rewind_restores_tree (18ms)".to_owned(),
                        ),
                        (
                            true,
                            "✓ guardian_test.escalates_high_risk_with_evidence (6ms)".to_owned(),
                        ),
                        (
                            true,
                            "✓ policy_test.explicit_deny_overrides_session_allow (2ms)".to_owned(),
                        ),
                        (
                            true,
                            "✓ pool_test.crash_isolates_sibling_sessions (41ms)".to_owned(),
                        ),
                        (
                            true,
                            "✓ acp_test.classifies_minus_32000_auth_required (4ms)".to_owned(),
                        ),
                        (false, "51 passed, 0 failed in 0.42s".to_owned()),
                    ],
                },
                BackgroundTask {
                    name: "Agent: parity-audit".to_owned(),
                    cwd: "~/git/necessary/bokstav".to_owned(),
                    status: TaskStatus::Running,
                    elapsed: "18s".to_owned(),
                    output: vec![
                        (false, "Scanning ACP & Codex event normalizers…".to_owned()),
                        (true, "✓ Checked 10 AgentItem variants".to_owned()),
                        (true, "✓ Verified OAuth elicitation handoff".to_owned()),
                        (
                            false,
                            "Comparing stream interruption edge cases…".to_owned(),
                        ),
                    ],
                },
                BackgroundTask {
                    name: "./x fixtures --verify".to_owned(),
                    cwd: "~/git/necessary/bokstav".to_owned(),
                    status: TaskStatus::Exited(0),
                    elapsed: "4.2s".to_owned(),
                    output: vec![
                        (
                            true,
                            "✓ wire.pc schema v15 verified (14/14 vectors)".to_owned(),
                        ),
                        (false, "Process exited cleanly with status 0".to_owned()),
                    ],
                },
                BackgroundTask {
                    name: "cargo test --lib graphics".to_owned(),
                    cwd: "~/git/necessary/dioxus-tui".to_owned(),
                    status: TaskStatus::Stopped,
                    elapsed: "11s".to_owned(),
                    output: vec![
                        (true, "✓ 5 graphics tests passed".to_owned()),
                        (false, "Stopped by user".to_owned()),
                    ],
                },
            ],

            mcp_selected: 2,
            mcp_action: 0,
            mcp_servers: vec![
                McpServer {
                    name: "nplan".to_owned(),
                    transport: "stdio",
                    endpoint: "nplan mcp".to_owned(),
                    state: McpState::Connected,
                    detail: "68 tools · 3 resources".to_owned(),
                    auth_url: None,
                },
                McpServer {
                    name: "linear".to_owned(),
                    transport: "http",
                    endpoint: "https://mcp.linear.app/mcp".to_owned(),
                    state: McpState::Connected,
                    detail: "14 tools · signed in".to_owned(),
                    auth_url: None,
                },
                McpServer {
                    name: "doop".to_owned(),
                    transport: "http",
                    endpoint: "https://n-doop.dingo-chicken.ts.net/mcp".to_owned(),
                    state: McpState::NeedsAuth,
                    detail: "session expired".to_owned(),
                    auth_url: Some(
                        "https://n-doop.dingo-chicken.ts.net/oauth/authorize?client_id=bokstav…"
                            .to_owned(),
                    ),
                },
                McpServer {
                    name: "storybook".to_owned(),
                    transport: "sse",
                    endpoint: "http://localhost:6006/mcp".to_owned(),
                    state: McpState::Disabled,
                    detail: "Space to enable".to_owned(),
                    auth_url: None,
                },
            ],

            rule_selected: 2,
            rules: vec![
                PolicyRuleItem {
                    allow: false,
                    scope: "always",
                    target: "git push --force".to_owned(),
                    locked: true,
                },
                PolicyRuleItem {
                    allow: false,
                    scope: "always",
                    target: "SSH outbound (*:22)".to_owned(),
                    locked: true,
                },
                PolicyRuleItem {
                    allow: true,
                    scope: "session",
                    target: "./x fixtures".to_owned(),
                    locked: false,
                },
                PolicyRuleItem {
                    allow: true,
                    scope: "session",
                    target: "gleam test".to_owned(),
                    locked: false,
                },
                PolicyRuleItem {
                    allow: true,
                    scope: "session",
                    target: "https://api.github.com:443".to_owned(),
                    locked: false,
                },
                PolicyRuleItem {
                    allow: true,
                    scope: "this turn",
                    target: "Write files in workspace".to_owned(),
                    locked: false,
                },
            ],
        }
    }
}

impl RuntimeUiState {
    pub(crate) fn active_model_id(&self) -> &'static str {
        let models = self.provider.models();
        models[self.model_idx.min(models.len() - 1)].0
    }

    pub(crate) fn running_task_count(&self) -> usize {
        self.tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Running)
            .count()
    }

    pub(crate) fn connected_mcp_count(&self) -> usize {
        self.mcp_servers
            .iter()
            .filter(|s| s.state == McpState::Connected)
            .count()
    }

    pub(crate) fn cycle_budget(&mut self) {
        self.budget_cap_usd = if self.budget_cap_usd < 5.0 {
            5.0
        } else if self.budget_cap_usd < 10.0 {
            10.0
        } else if self.budget_cap_usd < 20.0 {
            20.0
        } else {
            2.0
        };
    }

    pub(crate) fn filtered_saved_sessions(&self) -> Vec<&'static SavedSessionRow> {
        let q = self.resume_query.trim().to_ascii_lowercase();
        let list: Vec<_> = SAVED_SESSIONS
            .iter()
            .filter(|row| {
                q.is_empty()
                    || row.title.to_ascii_lowercase().contains(&q)
                    || row.repo.to_ascii_lowercase().contains(&q)
                    || row.harness.to_ascii_lowercase().contains(&q)
                    || row
                        .matches
                        .iter()
                        .any(|(_, snippet)| snippet.to_ascii_lowercase().contains(&q))
            })
            .collect();
        if list.is_empty() {
            SAVED_SESSIONS.iter().collect()
        } else {
            list
        }
    }

    pub(crate) fn handle_model_key(&mut self, key: &Key) -> Option<String> {
        let len = self.provider.models().len();
        match key.code {
            KeyCode::Tab => {
                self.provider = self.provider.next();
                self.model_idx = 0;
            }
            KeyCode::Up => self.model_idx = (self.model_idx + len - 1) % len,
            KeyCode::Down => self.model_idx = (self.model_idx + 1) % len,
            KeyCode::Left => self.effort = self.effort.step(-1),
            KeyCode::Right => self.effort = self.effort.step(1),
            KeyCode::Char(c @ '1'..='3') => self.model_idx = (c as u8 - b'1') as usize,
            KeyCode::Char('b' | 'B') => self.cycle_budget(),
            KeyCode::Enter => {
                return Some(format!(
                    "Switched to {} ({}) · effort: {}",
                    self.active_model_id(),
                    self.provider.label(),
                    self.effort.label()
                ));
            }
            _ => {}
        }
        None
    }

    pub(crate) fn handle_question_key(&mut self, key: &Key) -> Option<String> {
        let len = if self.question_step == 0 {
            Q1_OPTIONS.len()
        } else {
            Q2_OPTIONS.len()
        };
        match key.code {
            KeyCode::Up => self.question_cursor = (self.question_cursor + len - 1) % len,
            KeyCode::Down => self.question_cursor = (self.question_cursor + 1) % len,
            KeyCode::Left => {
                self.question_step = self.question_step.saturating_sub(1);
                self.question_cursor = 0;
            }
            KeyCode::Right | KeyCode::Tab => {
                self.question_step = (self.question_step + 1).min(1);
                self.question_cursor = 0;
            }
            KeyCode::Char(' ') => {
                if self.question_step == 0 {
                    self.q1_checked[self.question_cursor] = !self.q1_checked[self.question_cursor];
                } else {
                    self.q2_choice = self.question_cursor;
                }
            }
            KeyCode::Enter => {
                if self.question_step == 0 {
                    self.question_step = 1;
                    self.question_cursor = self.q2_choice;
                } else {
                    let count = self.q1_checked.iter().filter(|&&b| b).count();
                    let timing = Q2_OPTIONS[self.q2_choice].0;
                    return Some(format!(
                        "Submitted answers ({count} rewind options · {timing})"
                    ));
                }
            }
            _ => {}
        }
        None
    }

    pub(crate) fn handle_network_key(&mut self, key: &Key) -> Option<String> {
        match key.code {
            KeyCode::Up => self.net_selected = (self.net_selected + 2) % 3,
            KeyCode::Down => self.net_selected = (self.net_selected + 1) % 3,
            KeyCode::Char(c @ '1'..='3') => self.net_selected = (c as u8 - b'1') as usize,
            KeyCode::Char('e' | 'E') => self.net_write_to_repo = !self.net_write_to_repo,
            KeyCode::Enter => match self.net_selected {
                0 => {
                    return Some(format!(
                        "Allowed GET api.github.com:443 (write_to_repo: {})",
                        self.net_write_to_repo
                    ));
                }
                1 => {
                    if !self
                        .rules
                        .iter()
                        .any(|r| r.target == "https://api.github.com:443")
                    {
                        self.rules.push(PolicyRuleItem {
                            allow: true,
                            scope: "session",
                            target: "https://api.github.com:443".to_owned(),
                            locked: false,
                        });
                    }
                    return Some("Allowed api.github.com:443 for this session".to_owned());
                }
                _ => return Some("Denied network request — waiting for instructions".to_owned()),
            },
            _ => {}
        }
        None
    }

    pub(crate) fn handle_rewind_key(&mut self, key: &Key) -> Option<String> {
        let len = CHECKPOINTS.len();
        match key.code {
            KeyCode::Up => self.rewind_selected = (self.rewind_selected + len - 1) % len,
            KeyCode::Down => self.rewind_selected = (self.rewind_selected + 1) % len,
            KeyCode::Tab => self.rewind_scope = self.rewind_scope.next(),
            KeyCode::Char(c @ '1'..='4') => self.rewind_selected = (c as u8 - b'1') as usize,
            KeyCode::Enter => {
                let cp = &CHECKPOINTS[self.rewind_selected];
                return Some(format!(
                    "Rewound ({}) to {} · {}",
                    self.rewind_scope.label(),
                    cp.time,
                    cp.oid
                ));
            }
            _ => {}
        }
        None
    }

    pub(crate) fn handle_resume_key(&mut self, key: &Key) -> Option<String> {
        let len = self.filtered_saved_sessions().len();
        match key.code {
            KeyCode::Up if len > 0 => self.resume_selected = (self.resume_selected + len - 1) % len,
            KeyCode::Down if len > 0 => self.resume_selected = (self.resume_selected + 1) % len,
            KeyCode::Backspace => {
                self.resume_query.pop();
                self.resume_selected = 0;
            }
            KeyCode::Char('r' | 'R') if self.resume_query.is_empty() || key.ctrl => {
                if let Some(row) = self.active_sessions.iter_mut().find(|r| r.disconnected) {
                    row.disconnected = false;
                    row.status = "reconnected".to_owned();
                    return Some(format!("Reconnected session: {}", row.title));
                }
            }
            KeyCode::Char('f' | 'F') if key.ctrl => {
                let list = self.filtered_saved_sessions();
                if let Some(row) = list.get(self.resume_selected) {
                    return Some(format!("Forked session: {}", row.title));
                }
            }
            KeyCode::Char(ch) if !key.ctrl && !key.meta => {
                self.resume_query.push(ch);
                self.resume_selected = 0;
            }
            KeyCode::Enter => {
                let list = self.filtered_saved_sessions();
                if let Some(row) = list.get(self.resume_selected) {
                    return Some(format!("Resumed \"{}\" ({})", row.title, row.harness));
                }
            }
            _ => {}
        }
        None
    }

    pub(crate) fn handle_tasks_key(&mut self, key: &Key) -> Option<String> {
        let len = self.tasks.len();
        match key.code {
            KeyCode::Up if len > 0 => self.task_selected = (self.task_selected + len - 1) % len,
            KeyCode::Down if len > 0 => self.task_selected = (self.task_selected + 1) % len,
            KeyCode::Char('k' | 'K') if len > 0 => {
                let task = &mut self.tasks[self.task_selected];
                if task.status == TaskStatus::Running {
                    task.status = TaskStatus::Stopped;
                    task.output.push((false, "Stopped by user".to_owned()));
                    return Some(format!("Stopped background task: {}", task.name));
                }
            }
            KeyCode::Char('c' | 'C') => {
                let before = self.tasks.len();
                self.tasks.retain(|t| t.status == TaskStatus::Running);
                let removed = before.saturating_sub(self.tasks.len());
                self.task_selected = self.task_selected.min(self.tasks.len().saturating_sub(1));
                return Some(format!("Cleared {removed} finished tasks"));
            }
            _ => {}
        }
        None
    }

    pub(crate) fn handle_mcp_key(&mut self, key: &Key) -> Option<String> {
        let len = self.mcp_servers.len();
        match key.code {
            KeyCode::Up if len > 0 => self.mcp_selected = (self.mcp_selected + len - 1) % len,
            KeyCode::Down if len > 0 => self.mcp_selected = (self.mcp_selected + 1) % len,
            KeyCode::Char(c @ '1'..='3') => self.mcp_action = (c as u8 - b'1') as usize,
            KeyCode::Char(' ') if len > 0 => {
                let srv = &mut self.mcp_servers[self.mcp_selected];
                if srv.state == McpState::Disabled {
                    srv.state = McpState::Connected;
                    srv.detail = "8 tools · connected".to_owned();
                    return Some(format!("Enabled MCP server: {}", srv.name));
                } else {
                    srv.state = McpState::Disabled;
                    srv.detail = "Space to enable".to_owned();
                    return Some(format!("Disabled MCP server: {}", srv.name));
                }
            }
            KeyCode::Char('r' | 'R') if len > 0 => {
                let srv = &mut self.mcp_servers[self.mcp_selected];
                srv.state = McpState::Connected;
                srv.detail = "reconnected · ok".to_owned();
                return Some(format!("Reconnected MCP server: {}", srv.name));
            }
            KeyCode::Enter if len > 0 => {
                let srv = &mut self.mcp_servers[self.mcp_selected];
                match self.mcp_action {
                    0 => {
                        srv.state = McpState::Connected;
                        srv.detail = "signed in · 42 tools".to_owned();
                        return Some(format!("Signed in to {} via browser", srv.name));
                    }
                    1 => {
                        srv.state = McpState::Connected;
                        srv.detail = "reconnected · ok".to_owned();
                        return Some(format!("Reconnected {}", srv.name));
                    }
                    _ => {
                        srv.state = McpState::Disabled;
                        srv.detail = "Space to enable".to_owned();
                        return Some(format!("Disabled {} for this session", srv.name));
                    }
                }
            }
            _ => {}
        }
        None
    }

    pub(crate) fn handle_status_key(&mut self, key: &Key) -> Option<String> {
        let len = self.rules.len();
        match key.code {
            KeyCode::Up if len > 0 => self.rule_selected = (self.rule_selected + len - 1) % len,
            KeyCode::Down if len > 0 => self.rule_selected = (self.rule_selected + 1) % len,
            KeyCode::Char('b' | 'B') => {
                self.cycle_budget();
                return Some(format!(
                    "Updated session cap to ${:.2}",
                    self.budget_cap_usd
                ));
            }
            KeyCode::Char('x' | 'X') if len > 0 => {
                if self.rules[self.rule_selected].locked {
                    return Some("Locked safety rule cannot be revoked".to_owned());
                }
                let removed = self.rules.remove(self.rule_selected);
                self.rule_selected = self.rule_selected.min(self.rules.len().saturating_sub(1));
                return Some(format!("Revoked session rule: {}", removed.target));
            }
            _ => {}
        }
        None
    }
}
