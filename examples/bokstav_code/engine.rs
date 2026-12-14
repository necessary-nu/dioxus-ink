use crate::{ACTION, ACTION_TINT, DIFF_ADD_BG, OK, WARN, WARN_BG, runtime_state::RuntimeUiState};
use dioxus_ink::prelude::*;
use markdawn::{CorrelationId, Node, Parser, StreamItem, VecSink};
use std::collections::{BTreeSet, VecDeque};

pub(crate) const CHUNK_BYTES: usize = 84;
pub(crate) const CODE_PREVIEW_LINES: usize = 5;

pub(crate) fn preview_code_literal(literal: &str, max_lines: usize) -> (String, usize, usize) {
    let trimmed = literal.strip_suffix('\n').unwrap_or(literal);
    let lines: Vec<&str> = trimmed.lines().collect();
    let total = lines.len();
    if total <= max_lines {
        (trimmed.to_owned(), total, 0)
    } else {
        (lines[..max_lines].join("\n"), total, total - max_lines)
    }
}

pub(crate) fn code_block_key(turn_idx: usize, id: CorrelationId) -> String {
    format!("{turn_idx}:{id}")
}

pub(crate) const SESSION_STREAM_MD: &str = "\
Updated `SessionHandle::on_key` and `ComposerState::restore_draft` so pressing **Esc** cancels the active `nrun` turn without dropping queued input:

- Sends `CancelTurn` over WebTransport and clears `turn_active`
- Preserves composer buffer, cursor position, and non-empty queued follow-ups

| Check | Scope | Result |
| :--- | :--- | ---: |
| `esc_cancels_turn_and_keeps_queued_draft` | `session.rs` | **pass** |
| `repeated_esc_is_idempotent` | `session.rs` | **pass** |

> [!TIP]
> Type a follow-up right now while this response streams, press **Enter** to queue it, or press **Esc** to interrupt without losing your draft.
";

pub(crate) const DEMO_STREAM_MD: &str = "\
# Markdawn × Dioxus-Ink — Hardcore Render Showcase

## Typography, Inline Styles & Math

Streaming live through [markdawn](https://github.com/necessary-nu/markdawn) into [dioxus-ink](https://github.com/necessary-nu/dioxus-ink)[^1] (bare autolink: https://github.com/necessary-nu/dioxus-ink ). Inline stress test: **bold**, *italic*, ***bold italic***, ~~deprecated~~, ==highlighted==, `inline_code()`, inline math $O(n \\log n)$ & $\\sum_{i=1}^{n} w_i \\le C$, inline badge ![live](data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHdpZHRoPSI1MiIgaGVpZ2h0PSIxNiIgdmlld0JveD0iMCAwIDUyIDE2Ij48ZGVmcz48bGluZWFyR3JhZGllbnQgaWQ9ImciIHgxPSIwIiB5MT0iMCIgeDI9IjEiIHkyPSIwIj48c3RvcCBvZmZzZXQ9IjAlIiBzdG9wLWNvbG9yPSIjZjJhN2I4Ii8+PHN0b3Agb2Zmc2V0PSI1MCUiIHN0b3AtY29sb3I9IiNkNGI4ZjciLz48c3RvcCBvZmZzZXQ9IjEwMCUiIHN0b3AtY29sb3I9IiNhOGRmYzEiLz48L2xpbmVhckdyYWRpZW50PjwvZGVmcz48cmVjdCB4PSIxIiB5PSIxIiB3aWR0aD0iNTAiIGhlaWdodD0iMTQiIHJ4PSI3IiBmaWxsPSIjMWMxZTNkIiBzdHJva2U9InVybCgjZykiIHN0cm9rZS13aWR0aD0iMS41Ii8+PGNpcmNsZSBjeD0iMTAiIGN5PSI4IiByPSIzIiBmaWxsPSIjYThkZmMxIi8+PHBhdGggZD0iTTE4IDExIEwyMyA2IEwyOCA5IEwzNCA1IEw0MSA4IEw0NSA1IiBmaWxsPSJub25lIiBzdHJva2U9InVybCgjZykiIHN0cm9rZS13aWR0aD0iMS44IiBzdHJva2UtbGluZWNhcD0icm91bmQiIHN0cm9rZS1saW5lam9pbj0icm91bmQiLz48L3N2Zz4=), and wide Unicode `日本語テスト` · `∀x ∈ ℝ: λx. x² → ∞`[^osc].\\
Hard line break verified right here on a fresh terminal row.

$$
\\int_{-\\infty}^{\\infty} e^{-x^2}\\,dx = \\sqrt{\\pi}, \\qquad \\sum_{n=1}^{\\infty} \\frac{1}{n^2} = \\frac{\\pi^2}{6}
$$

$$
H(p, q) = -\\sum_{x \\in \\mathcal{X}} p(x) \\log \\frac{q(x)}{p(x)}, \\qquad R(\\theta) = \\begin{pmatrix} \\cos\\theta & -\\sin\\theta \\\\ \\sin\\theta & \\cos\\theta \\end{pmatrix}
$$

![Bokstav frame latency curve](data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHdpZHRoPSI1MjAiIGhlaWdodD0iMTI0IiB2aWV3Qm94PSIwIDAgNTIwIDEyNCI+PGRlZnM+PGxpbmVhckdyYWRpZW50IGlkPSJhIiB4MT0iMCIgeTE9IjAiIHgyPSIwIiB5Mj0iMSI+PHN0b3Agb2Zmc2V0PSIwJSIgc3RvcC1jb2xvcj0iI2YyYTdiOCIgc3RvcC1vcGFjaXR5PSIwLjM1Ii8+PHN0b3Agb2Zmc2V0PSIxMDAlIiBzdG9wLWNvbG9yPSIjYTZiOGY1IiBzdG9wLW9wYWNpdHk9IjAuMDIiLz48L2xpbmVhckdyYWRpZW50PjxsaW5lYXJHcmFkaWVudCBpZD0ibCIgeDE9IjAiIHkxPSIwIiB4Mj0iMSIgeTI9IjAiPjxzdG9wIG9mZnNldD0iMCUiIHN0b3AtY29sb3I9IiNmMmE3YjgiLz48c3RvcCBvZmZzZXQ9IjQ1JSIgc3RvcC1jb2xvcj0iI2Q0YjhmNyIvPjxzdG9wIG9mZnNldD0iODAlIiBzdG9wLWNvbG9yPSIjYTZiOGY1Ii8+PHN0b3Agb2Zmc2V0PSIxMDAlIiBzdG9wLWNvbG9yPSIjYThkZmMxIi8+PC9saW5lYXJHcmFkaWVudD48L2RlZnM+PHJlY3QgeD0iMSIgeT0iMSIgd2lkdGg9IjUxOCIgaGVpZ2h0PSIxMjIiIHJ4PSIxMCIgZmlsbD0iIzFjMWUzZCIgc3Ryb2tlPSIjMzAzMzVjIiBzdHJva2Utd2lkdGg9IjEuNSIvPjxnIHN0cm9rZT0iIzJhMmQ1NCIgc3Ryb2tlLXdpZHRoPSIxIj48bGluZSB4MT0iMjAiIHkxPSIzMCIgeDI9IjUwMCIgeTI9IjMwIi8+PGxpbmUgeDE9IjIwIiB5MT0iNjIiIHgyPSI1MDAiIHkyPSI2MiIvPjxsaW5lIHgxPSIyMCIgeTE9Ijk0IiB4Mj0iNTAwIiB5Mj0iOTQiLz48L2c+PHBhdGggZD0iTTI4IDkyQzgwIDg4IDEwOCA0MiAxNjAgNDhTMjQwIDI0IDI5NiAzNCAzODYgMTggNDQwIDI2IDQ4MiAyMiA0OTYgMjBWMTA0SDI4WiIgZmlsbD0idXJsKCNhKSIvPjxwYXRoIGQ9Ik0yOCA5MkM4MCA4OCAxMDggNDIgMTYwIDQ4UzI0MCAyNCAyOTYgMzQgMzg2IDE4IDQ0MCAyNiA0ODIgMjIgNDk2IDIwIiBmaWxsPSJub25lIiBzdHJva2U9InVybCgjbCkiIHN0cm9rZS13aWR0aD0iMyIgc3Ryb2tlLWxpbmVjYXA9InJvdW5kIi8+PGNpcmNsZSBjeD0iMjgiIGN5PSI5MiIgcj0iNSIgZmlsbD0iI2YyYTdiOCIgc3Ryb2tlPSIjMWMxZTNkIiBzdHJva2Utd2lkdGg9IjIiLz48Y2lyY2xlIGN4PSIxNjAiIGN5PSI0OCIgcj0iNSIgZmlsbD0iI2Q0YjhmNyIgc3Ryb2tlPSIjMWMxZTNkIiBzdHJva2Utd2lkdGg9IjIiLz48Y2lyY2xlIGN4PSIyOTYiIGN5PSIzNCIgcj0iNSIgZmlsbD0iI2E2YjhmNSIgc3Ryb2tlPSIjMWMxZTNkIiBzdHJva2Utd2lkdGg9IjIiLz48Y2lyY2xlIGN4PSI0NDAiIGN5PSIyNiIgcj0iNSIgZmlsbD0iI2YwY2ZhMCIgc3Ryb2tlPSIjMWMxZTNkIiBzdHJva2Utd2lkdGg9IjIiLz48Y2lyY2xlIGN4PSI0OTYiIGN5PSIyMCIgcj0iNS41IiBmaWxsPSIjYThkZmMxIiBzdHJva2U9IiMxYzFlM2QiIHN0cm9rZS13aWR0aD0iMiIvPjwvc3ZnPg==)

---

### 1. Collapsible Rust Source (23 lines · starts folded to 5)

```rust
use dioxus_ink::prelude::*;
use markdawn::{CorrelationId, Node, StreamItem};

/// Apply one incremental markdawn delta to the live block list.
pub fn apply_delta(blocks: &mut Vec<StreamBlock>, item: StreamItem<Node<()>>) {
    match item {
        StreamItem::Upsert(e) => {
            if let Some(slot) = blocks.iter_mut().find(|b| b.id == e.id) {
                slot.provisional = e.provisional;
                slot.node = e.node;
            } else {
                blocks.push(StreamBlock::from_emission(e));
            }
        }
        StreamItem::Delete { id } => blocks.retain(|b| b.id != id),
    }
}

pub fn hit_test_scrolled(target: BoxRef, mouse: Mouse, scroll_y: usize) -> bool {
    target
        .measure()
        .is_some_and(|m| m.contains(mouse.x, mouse.y.saturating_add(scroll_y)))
}
```

### 2. Collapsible Silo Source (33 lines · starts folded to 5)

```silo
# Stack-typed classification and algebraic effect loop in Silo
:fn describe ( IntKind -> Str )
  :match
    | 0     => \"zero\"
    | 1     => \"one\"
    | 2..10 => \"a few\"
    | _     => \"many\"
  :end
:end

:fn make-adder ( IntKind -> [IntKind -> IntKind] )
  pop-> delta
  [ delta + ]
:end

:fn distance ( F64 F64 F64 F64 -> F64 )
  pop-> y2 pop-> x2 pop-> y1 pop-> x1
  x2 x1 - pop-> dx
  y2 y1 - pop-> dy
  dx dx * dy dy * + sqrt
:end

# Loops with runtime exit conditions declare +Div alongside +Console
:fn countdown ( IntKind -> ) +Console +Div
  :loop
    dup 0 <= :if drop :break :end
    dup describe print
    1 -
  :end
:end

10 make-adder pop-> add10
5 add10 .call
```

#### Short Snippet (≤ 5 lines · stays open, copy-only bar)

```rust
let mut parser = Parser::<()>::builder().with_all().build();
parser.push_str(chunk, &mut sink)?;
```

---

### 3. Multi-Alignment GFM Table

| Stage | Status | Primitive | Complexity | Latency |
| :--- | :---: | :--- | :---: | ---: |
| **Stream** | ==active== | `Parser::push_str` | $O(\\|\\Delta\\|)$ | `0.18ms` |
| **Highlight** | ✓ live | `ntreesitter` (`rust` + `silo`) | $O(k)$ | `0.42ms` |
| **Layout** | ✓ live | `taffy` flexbox (`日本語`) | $O(n)$ | `0.31ms` |
| **Viewport** | ✓ live | `content_offset_y` | $O(1)$ | `0.04ms` |
| ~~Legacy~~ | ✗ cut | ~~turn-swap scroll~~ | — | `0.00ms` |

### 4. Nested Lists, Custom Ordered Start & Task Checklist

- Level 1 bullet (`•`): **Streaming delta pipeline**
  - Level 2 bullet (`◦`): Keyed `CorrelationId` reconciliation
    - Level 3 bullet (`▪`): Patches only the ==provisional== tail block
    - Level 3 bullet (`▪`): Preserves scroll offset & box metrics
  - Level 2 bullet (`◦`): Native `dioxus-ink` cell grid diffing

42. Custom-start ordered step (`42.`): Enable SGR 1006 mouse tracking
43. Handle `Down` → `Drag` → `Up` selection & OSC 52 clipboard write
44. Restore terminal modes atomically on `Ctrl+C` or `Drop`

- [x] Continuous vertical transcript scroll (wheel & `PgUp`/`PgDn`)
- [x] Collapsible 5-line code cards with one-click `copy` & `^E` toggle
- [x] Drag-to-select highlight + OSC 52 copy: [markdawn](https://github.com/necessary-nu/markdawn)
- [ ] Type a follow-up prompt below while scrolling or streaming

---

### 5. Deeply Nested Blockquotes & Definition Lists

> Outer quote: terminal UIs don't need browser engines to render rich prose.
>
> > Second level: `markdawn` streams AST blocks incrementally so *every* frame stays responsive.
> >
> > > Third level: even **triple-nested** quotes with `inline code` and ==highlights== reflow cleanly on resize.

CorrelationId
: Stable block identity emitted by `markdawn::Parser::push_str` so provisional blocks patch in place instead of flickering.

OSC 8
: Terminal hyperlink escape (`ESC ] 8 ; ; uri ST`) enabling clickable URLs without polluting visible cell widths.

OSC 52
: Terminal clipboard write protocol (`ESC ] 52 ; c ; base64 BEL`) used by drag selection and code-block `copy`.

---

##### Heading 5 — Semantic Admonitions (Italic)

###### Heading 6 — All Five GitHub Alert Variants (Dim Italic)

> [!NOTE]
> Bare GFM autolink URL: https://github.com/necessary-nu/markdawn — clickable via OSC 8 in modern terminals.

> [!TIP]
> Click `▸ Show all` (or press `^E`) to fold/unfold code blocks, click `copy` for raw source, or drag anywhere to select & copy text.

> [!IMPORTANT]
> Streaming invariants enforced on every frame:
>
> - Zero raw 16-color ANSI escapes in themed output
> - Wide CJK/emoji graphemes never split across cell clip boundaries

> [!WARNING]
> While SGR 1006 mouse capture is active, hold **Shift** (or **Option**) if you explicitly want native terminal selection instead of in-app selection.

> [!CAUTION]
> Untrusted URL schemes (such as `javascript:`) and embedded cursor-repositioning escapes are stripped before reaching the terminal.

[^1]: Full streaming CommonMark + GFM + math + alerts + definition lists powered by [markdawn](https://github.com/necessary-nu/markdawn).

[^osc]: OSC 8 hyperlinks and OSC 52 clipboard writes work natively in Ghostty, iTerm2, Kitty, WezTerm, Alacritty, and tmux.
";

pub(crate) const APPROVAL_RESULT_MD: &str = "\
## Wire Fixtures & Integration Complete

Ran `./x fixtures && ./x integration` under `nrun` policy on `macbook-pro`:

- Regenerated `protocol/fixtures/wire.pc` (**schema v15** with `ClientFrame::CancelTurn`)
- Verified Postcard round-trip compatibility across Gleam daemon and Rust SDK

| Suite | Passed | Duration |
| :--- | ---: | ---: |
| `wire::fixtures` | 14/14 | `0.42s` |
| `sdk::integration` | 28/28 | `1.31s` |

> [!TIP]
> Ready to commit on `feat/tui-composer` or type `/plan` to inspect remaining `nplan` tasks.
";

pub(crate) const APPROVAL_CHOICES: &[(&str, &str, &str)] = &[
    ("1.", "Yes", "Enter"),
    (
        "2.",
        "Yes, and don't ask again for ./x fixtures / ./x integration in bokstav",
        "nrun policy",
    ),
    ("3.", "No, and tell Bokstav what to do differently", "Esc"),
];

#[derive(Clone, Copy)]
pub(crate) struct SlashCommand {
    pub(crate) cmd: &'static str,
    pub(crate) desc: &'static str,
    pub(crate) hint: &'static str,
}

pub(crate) const COMMANDS: &[SlashCommand] = &[
    SlashCommand {
        cmd: "/demo",
        desc: "Stream a full markdawn showcase (table, tasks, code block, alert)",
        hint: "markdawn",
    },
    SlashCommand {
        cmd: "/plan",
        desc: "Inspect nplan work breakdown and spec coverage",
        hint: "nplan",
    },
    SlashCommand {
        cmd: "/approve",
        desc: "Open the interactive Bash tool approval prompt",
        hint: "nrun gate",
    },
    SlashCommand {
        cmd: "/model",
        desc: "Switch provider, model, reasoning effort, and session cap",
        hint: "F5",
    },
    SlashCommand {
        cmd: "/ask",
        desc: "Open the multiple-choice user question prompt",
        hint: "F6",
    },
    SlashCommand {
        cmd: "/network",
        desc: "Review a high-risk network request with editable parameters",
        hint: "F7",
    },
    SlashCommand {
        cmd: "/subagent",
        desc: "Live session with compaction, plan, subagent, and steering",
        hint: "F8",
    },
    SlashCommand {
        cmd: "/rewind",
        desc: "Restore files and/or conversation to an earlier checkpoint",
        hint: "F9",
    },
    SlashCommand {
        cmd: "/resume",
        desc: "Switch active sessions, reconnect, or search past transcripts",
        hint: "F10",
    },
    SlashCommand {
        cmd: "/tasks",
        desc: "Inspect background shells and subagents with live output",
        hint: "F11",
    },
    SlashCommand {
        cmd: "/mcp",
        desc: "Manage MCP servers and OAuth sign-in",
        hint: "F12",
    },
    SlashCommand {
        cmd: "/status",
        desc: "View session usage, budget limit, rules, and worktree status",
        hint: "status",
    },
    SlashCommand {
        cmd: "/clear",
        desc: "Reset conversation turns and return to Welcome",
        hint: "session",
    },
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Screen {
    Welcome,
    Session,
    Approval,
    Palette,
    Model,
    Question,
    NetworkApproval,
    SubagentSession,
    Rewind,
    Resume,
    Tasks,
    Mcp,
    Status,
}

impl Screen {
    pub(crate) fn from_arg(arg: &str) -> Option<Self> {
        match arg {
            "1" | "welcome" => Some(Self::Welcome),
            "2" | "session" => Some(Self::Session),
            "3" | "approval" => Some(Self::Approval),
            "4" | "palette" => Some(Self::Palette),
            "5" | "model" => Some(Self::Model),
            "6" | "ask" | "question" => Some(Self::Question),
            "7" | "network" => Some(Self::NetworkApproval),
            "8" | "subagent" => Some(Self::SubagentSession),
            "9" | "rewind" => Some(Self::Rewind),
            "10" | "resume" => Some(Self::Resume),
            "11" | "tasks" => Some(Self::Tasks),
            "12" | "mcp" => Some(Self::Mcp),
            "13" | "status" => Some(Self::Status),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mode {
    Plan,
    AcceptEdits,
    Approval,
}

impl Mode {
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Plan => Self::AcceptEdits,
            Self::AcceptEdits => Self::Approval,
            Self::Approval => Self::Plan,
        }
    }

    pub(crate) fn badge(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Plan => ("▸ plan mode", ACTION, ACTION_TINT),
            Self::AcceptEdits => ("▸▸ accept edits", OK, DIFF_ADD_BG),
            Self::Approval => ("▲ approval", WARN, WARN_BG),
        }
    }
}

#[derive(Clone, PartialEq)]
pub(crate) struct StreamBlock {
    pub(crate) id: CorrelationId,
    pub(crate) provisional: bool,
    pub(crate) node: Node<()>,
}

pub(crate) struct MarkdownStream {
    parser: Parser<()>,
    pub(crate) blocks: Vec<StreamBlock>,
    source: String,
    cursor: usize,
    pub(crate) finished: bool,
}

impl MarkdownStream {
    pub(crate) fn new(source: impl Into<String>) -> Self {
        Self {
            parser: Parser::<()>::builder().with_all().build(),
            blocks: Vec::new(),
            source: source.into(),
            cursor: 0,
            finished: false,
        }
    }

    fn apply_sink(&mut self, sink: VecSink<Node<()>>) {
        for item in sink.into_items() {
            match item {
                StreamItem::Upsert(emission) => {
                    if let Some(existing) = self.blocks.iter_mut().find(|b| b.id == emission.id) {
                        existing.provisional = emission.provisional;
                        existing.node = emission.node;
                    } else {
                        self.blocks.push(StreamBlock {
                            id: emission.id,
                            provisional: emission.provisional,
                            node: emission.node,
                        });
                    }
                }
                StreamItem::Delete { id } => self.blocks.retain(|b| b.id != id),
            }
        }
    }

    pub(crate) fn step(&mut self, max_bytes: usize) -> bool {
        if self.finished {
            return false;
        }
        if self.cursor >= self.source.len() {
            return self.finish();
        }
        let mut end = (self.cursor + max_bytes).min(self.source.len());
        while end < self.source.len() && !self.source.is_char_boundary(end) {
            end += 1;
        }
        let chunk = self.source[self.cursor..end].to_owned();
        self.cursor = end;
        let mut sink = VecSink::new();
        let _ = self.parser.push_str(&chunk, &mut sink);
        self.apply_sink(sink);
        if self.cursor >= self.source.len() {
            self.finish();
        }
        true
    }

    pub(crate) fn finish(&mut self) -> bool {
        if self.finished {
            return false;
        }
        self.finished = true;
        let mut sink = VecSink::new();
        let _ = self.parser.finish(&mut sink);
        self.apply_sink(sink);
        true
    }

    pub(crate) fn finish_all(&mut self) {
        while !self.finished {
            self.step(256);
        }
    }

    pub(crate) fn provisional_count(&self) -> usize {
        self.blocks.iter().filter(|b| b.provisional).count()
    }

    pub(crate) fn approx_tokens(&self) -> usize {
        (self.cursor / 4).max(usize::from(self.cursor > 0))
    }
}

pub(crate) struct Turn {
    pub(crate) prompt: String,
    pub(crate) time: &'static str,
    pub(crate) show_sample_tools: bool,
    pub(crate) stream: MarkdownStream,
    pub(crate) cancelled: bool,
}

pub(crate) struct ComposerState {
    pub(crate) text: String,
    pub(crate) cursor: usize,
}

impl ComposerState {
    pub(crate) fn new(initial: &str) -> Self {
        Self {
            text: initial.to_owned(),
            cursor: initial.len(),
        }
    }

    pub(crate) fn set(&mut self, value: impl Into<String>) {
        self.text = value.into();
        self.cursor = self.text.len();
    }

    pub(crate) fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
    }

    pub(crate) fn insert_char(&mut self, ch: char) {
        let idx = self.cursor.min(self.text.len());
        self.text.insert(idx, ch);
        self.cursor = idx + ch.len_utf8();
    }

    pub(crate) fn insert_str(&mut self, s: &str) {
        let cleaned: String = s
            .chars()
            .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
            .collect();
        let idx = self.cursor.min(self.text.len());
        self.text.insert_str(idx, &cleaned);
        self.cursor = idx + cleaned.len();
    }

    pub(crate) fn backspace(&mut self) {
        let idx = self.cursor.min(self.text.len());
        if let Some((prev, _)) = self.text[..idx].char_indices().next_back() {
            self.text.remove(prev);
            self.cursor = prev;
        }
    }

    pub(crate) fn delete(&mut self) {
        let idx = self.cursor.min(self.text.len());
        if idx < self.text.len() {
            self.text.remove(idx);
        }
    }

    pub(crate) fn move_left(&mut self) {
        let idx = self.cursor.min(self.text.len());
        if let Some((prev, _)) = self.text[..idx].char_indices().next_back() {
            self.cursor = prev;
        }
    }

    pub(crate) fn move_right(&mut self) {
        let idx = self.cursor.min(self.text.len());
        if let Some(ch) = self.text[idx..].chars().next() {
            self.cursor = idx + ch.len_utf8();
        }
    }

    pub(crate) fn set_cursor_col(&mut self, col: usize) {
        let mut byte_idx = self.text.len();
        for (i, (idx, _)) in self.text.char_indices().enumerate() {
            if i == col {
                byte_idx = idx;
                break;
            }
        }
        self.cursor = byte_idx;
    }

    pub(crate) fn split_at_cursor(&self) -> (&str, &str, &str) {
        let idx = self.cursor.min(self.text.len());
        let before = &self.text[..idx];
        let rest = &self.text[idx..];
        match rest.chars().next() {
            Some(ch) => {
                let n = ch.len_utf8();
                (before, &rest[..n], &rest[n..])
            }
            None => (before, " ", ""),
        }
    }
}

pub(crate) struct SessionEngine {
    pub(crate) screen: Screen,
    pub(crate) mode: Mode,
    pub(crate) composer: ComposerState,
    pub(crate) selected: usize,
    pub(crate) expanded_tools: bool,
    pub(crate) expanded_code_blocks: BTreeSet<String>,
    pub(crate) turns: Vec<Turn>,
    pub(crate) scroll_y: usize,
    pub(crate) auto_follow: bool,
    pub(crate) max_scroll: usize,
    pub(crate) viewport_height: usize,
    pub(crate) drag_anchor: Option<(usize, usize)>,
    pub(crate) drag_moved: bool,
    pub(crate) queued: VecDeque<String>,
    pub(crate) toast: Option<String>,
    pub(crate) decision: Option<String>,
    pub(crate) pending_cmd: String,
    pub(crate) runtime: RuntimeUiState,
    pub(crate) last_tick: u64,
    snapshot_mode: bool,
}

impl SessionEngine {
    pub(crate) fn new(start: Screen, snapshot_mode: bool) -> Self {
        let mut initial_turn = Turn {
            prompt: "Wire Esc cancellation in the TUI composer so an active nrun turn stops cleanly without dropping queued input, then run ./x test.".to_owned(),
            time: "20:42",
            show_sample_tools: true,
            stream: MarkdownStream::new(SESSION_STREAM_MD),
            cancelled: false,
        };
        if snapshot_mode {
            initial_turn.stream.finish_all();
        } else {
            initial_turn.stream.step(CHUNK_BYTES * 2);
        }

        let (mode, initial_draft) = match start {
            Screen::Session => (
                Mode::AcceptEdits,
                "Now show a streaming markdawn table with /demo",
            ),
            Screen::Approval | Screen::NetworkApproval => (Mode::Approval, ""),
            Screen::Palette => (Mode::Plan, "/"),
            Screen::SubagentSession => (
                Mode::AcceptEdits,
                "Also include a regression test for expired OAuth tokens",
            ),
            _ => (Mode::Plan, ""),
        };

        Self {
            screen: start,
            mode,
            composer: ComposerState::new(initial_draft),
            selected: 0,
            expanded_tools: true,
            expanded_code_blocks: BTreeSet::new(),
            turns: vec![initial_turn],
            scroll_y: 0,
            auto_follow: true,
            max_scroll: 0,
            viewport_height: 24,
            drag_anchor: None,
            drag_moved: false,
            queued: VecDeque::new(),
            toast: None,
            decision: None,
            pending_cmd: "./x fixtures && ./x integration".to_owned(),
            runtime: RuntimeUiState::default(),
            last_tick: 0,
            snapshot_mode,
        }
    }

    pub(crate) fn latest_turn(&self) -> &Turn {
        self.turns.last().expect("at least one turn exists")
    }

    pub(crate) fn sync_scroll_bounds(&mut self, viewport_height: usize, content_height: usize) {
        self.viewport_height = viewport_height.max(1);
        self.max_scroll = content_height.saturating_sub(self.viewport_height);
        if self.auto_follow {
            self.scroll_y = self.max_scroll;
        } else {
            self.scroll_y = self.scroll_y.min(self.max_scroll);
        }
    }

    pub(crate) fn scroll_by(&mut self, delta: isize) {
        if self.max_scroll == 0 {
            self.scroll_y = 0;
            self.auto_follow = true;
            return;
        }
        let next = (self.scroll_y as isize + delta).clamp(0, self.max_scroll as isize) as usize;
        self.scroll_y = next;
        self.auto_follow = next >= self.max_scroll;
    }

    pub(crate) fn jump_to_bottom(&mut self) {
        self.scroll_y = self.max_scroll;
        self.auto_follow = true;
    }

    pub(crate) fn toggle_code_block(&mut self, key: &str) {
        if !self.expanded_code_blocks.remove(key) {
            self.expanded_code_blocks.insert(key.to_owned());
        }
    }

    pub(crate) fn toggle_all_code_blocks(&mut self) {
        let mut keys = Vec::new();
        for (turn_idx, turn) in self.turns.iter().enumerate() {
            for block in &turn.stream.blocks {
                if let Node::CodeBlock { literal, .. } = &block.node {
                    let (_, _, hidden) = preview_code_literal(literal, CODE_PREVIEW_LINES);
                    if hidden > 0 {
                        keys.push(code_block_key(turn_idx, block.id));
                    }
                }
            }
        }
        if keys.is_empty() {
            return;
        }
        let all_expanded = keys.iter().all(|k| self.expanded_code_blocks.contains(k));
        if all_expanded {
            self.expanded_code_blocks.clear();
            self.toast = Some(format!(
                "Collapsed {} code blocks to {CODE_PREVIEW_LINES} lines (^E to expand)",
                keys.len()
            ));
        } else {
            let count = keys.len();
            self.expanded_code_blocks.extend(keys);
            self.toast = Some(format!("Expanded {count} code blocks (^E to collapse)"));
        }
    }

    pub(crate) fn is_streaming(&self) -> bool {
        self.turns.last().is_some_and(|t| !t.stream.finished)
    }

    pub(crate) fn advance_to(&mut self, tick: u64) {
        if tick == self.last_tick {
            return;
        }
        let steps = tick.saturating_sub(self.last_tick).min(4);
        self.last_tick = tick;

        if self.screen == Screen::SubagentSession {
            if self.runtime.subagent_running
                && tick.is_multiple_of(8)
                && self.runtime.subagent_passed < 51
            {
                self.runtime.subagent_passed += 1;
                if self.runtime.subagent_passed >= 51 {
                    self.runtime.subagent_running = false;
                }
            }
            return;
        }
        if self.screen != Screen::Session {
            return;
        }

        for _ in 0..steps {
            if let Some(turn) = self.turns.last_mut()
                && !turn.stream.finished
            {
                turn.stream.step(CHUNK_BYTES);
            }
            if !self.is_streaming()
                && let Some(next_prompt) = self.queued.pop_front()
            {
                self.start_prompt_turn(next_prompt);
                break;
            }
        }
    }

    pub(crate) fn switch_screen(&mut self, target: Screen) {
        self.screen = target;
        self.toast = None;
        match target {
            Screen::Welcome => {
                self.mode = Mode::Plan;
                self.composer.clear();
            }
            Screen::Session => {
                self.mode = Mode::AcceptEdits;
                self.auto_follow = true;
                if self.turns.len() == 1 && self.turns[0].stream.finished && !self.snapshot_mode {
                    self.turns[0].stream = MarkdownStream::new(SESSION_STREAM_MD);
                    self.turns[0].stream.step(CHUNK_BYTES * 2);
                    self.turns[0].cancelled = false;
                }
            }
            Screen::Approval => {
                self.mode = Mode::Approval;
                self.selected = 0;
                self.decision = None;
            }
            Screen::Palette => {
                self.mode = Mode::Plan;
                self.selected = 0;
                if !self.composer.text.starts_with('/') {
                    self.composer.set("/");
                }
            }
            Screen::NetworkApproval => {
                self.mode = Mode::Approval;
                self.composer.clear();
            }
            Screen::SubagentSession => {
                self.mode = Mode::AcceptEdits;
                self.composer.clear();
            }
            Screen::Model
            | Screen::Question
            | Screen::Rewind
            | Screen::Resume
            | Screen::Tasks
            | Screen::Mcp
            | Screen::Status => {
                self.composer.clear();
            }
        }
    }

    fn start_prompt_turn(&mut self, prompt: String) {
        let lower = prompt.to_ascii_lowercase();
        if lower.contains("fixture") || lower.contains("bash") || lower.contains("approve") {
            self.pending_cmd = if lower.contains("fixture") {
                "./x fixtures && ./x integration".to_owned()
            } else {
                format!("./x run --prompt {:?}", prompt)
            };
            self.screen = Screen::Approval;
            self.mode = Mode::Approval;
            self.selected = 0;
            self.decision = None;
            return;
        }

        let mut stream = MarkdownStream::new(build_markdown_response(&prompt));
        stream.step(CHUNK_BYTES * 2);
        self.turns.push(Turn {
            prompt,
            time: "now",
            show_sample_tools: false,
            stream,
            cancelled: false,
        });
        self.auto_follow = true;
        self.screen = Screen::Session;
        self.mode = Mode::AcceptEdits;
        self.toast = None;
    }

    pub(crate) fn handle_mouse_click_composer(&mut self, rel_x: usize) {
        // Composer row has 1-cell left padding + "❯ " (2 cells) = 3-cell prefix.
        let char_col = rel_x.saturating_sub(3);
        self.composer.set_cursor_col(char_col);
    }

    pub(crate) fn handle_mouse_scroll(&mut self, up: bool) {
        match self.screen {
            Screen::Session => self.scroll_by(if up { -3 } else { 3 }),
            Screen::Approval | Screen::Palette => {
                self.move_selection(if up { -1 } else { 1 });
            }
            Screen::Welcome | Screen::SubagentSession => {}
            _ => {
                let dir = if up { KeyCode::Up } else { KeyCode::Down };
                self.handle_runtime_key(&Key::press(dir));
            }
        }
    }

    pub(crate) fn click_approval_choice(&mut self, idx: usize) {
        if self.screen == Screen::Approval && idx < APPROVAL_CHOICES.len() {
            self.selected = idx;
            self.handle_enter();
        }
    }

    pub(crate) fn click_palette_item(&mut self, idx: usize) {
        if self.screen == Screen::Palette {
            let list = filtered_commands(&self.composer.text);
            if let Some(entry) = list.get(idx) {
                self.run_slash_command(entry.cmd);
            }
        }
    }

    pub(crate) fn handle_paste(&mut self, text: &str) {
        if self.screen == Screen::Approval {
            return;
        }
        self.composer.insert_str(text);
        if self.composer.text.starts_with('/') && self.screen != Screen::Palette {
            self.screen = Screen::Palette;
            self.selected = 0;
        }
    }

    fn handle_ctrl_key(&mut self, code: &KeyCode, app: dioxus_ink::runtime::App) -> bool {
        match code {
            KeyCode::Char('c') | KeyCode::Char('C') => {
                if let Some(text) = app.selected_text().filter(|t| !t.trim().is_empty()) {
                    let chars = text.chars().count();
                    app.copy_to_clipboard(&text);
                    app.set_selection(None);
                    self.toast = Some(format!("Copied {chars} chars to clipboard"));
                } else {
                    app.exit(Ok(0));
                }
                true
            }
            KeyCode::Char('q') | KeyCode::Char('Q') => {
                app.exit(Ok(0));
                true
            }
            KeyCode::Char('o') | KeyCode::Char('O') => {
                self.expanded_tools = !self.expanded_tools;
                true
            }
            KeyCode::Char('e') | KeyCode::Char('E') => {
                self.toggle_all_code_blocks();
                true
            }
            KeyCode::Char('t') | KeyCode::Char('T') if self.screen == Screen::SubagentSession => {
                self.runtime.plan_visible = !self.runtime.plan_visible;
                true
            }
            KeyCode::Char('u') | KeyCode::Char('U') => {
                self.composer.clear();
                if self.screen == Screen::Palette {
                    self.screen = Screen::Session;
                }
                true
            }
            _ => false,
        }
    }

    fn handle_composer_key(&mut self, key: Key) {
        match key.code {
            KeyCode::Left => self.composer.move_left(),
            KeyCode::Right => self.composer.move_right(),
            KeyCode::Home => self.composer.cursor = 0,
            KeyCode::End => self.composer.cursor = self.composer.text.len(),
            KeyCode::Backspace => {
                self.composer.backspace();
                if self.screen == Screen::Palette && !self.composer.text.starts_with('/') {
                    self.screen = Screen::Welcome;
                }
                self.selected = 0;
            }
            KeyCode::Delete => self.composer.delete(),
            KeyCode::Char(ch) if !key.ctrl && !key.meta => {
                self.composer.insert_char(ch);
                if self.composer.text.starts_with('/') && self.screen != Screen::Palette {
                    self.screen = Screen::Palette;
                    self.selected = 0;
                } else if self.screen == Screen::Palette {
                    self.selected = 0;
                }
            }
            _ => {}
        }
    }

    pub(crate) fn handle_key(&mut self, key: Key, app: dioxus_ink::runtime::App) {
        if key.is_release() {
            return;
        }
        if key.ctrl && self.handle_ctrl_key(&key.code, app) {
            return;
        }
        if key.meta
            && let KeyCode::Char(c @ '1'..='4') = key.code
            && let Some(target) = Screen::from_arg(&c.to_string())
        {
            app.set_selection(None);
            self.switch_screen(target);
            return;
        }
        match key.code {
            KeyCode::Function(n @ 1..=12) => {
                if let Some(target) = Screen::from_arg(&n.to_string()) {
                    app.set_selection(None);
                    self.switch_screen(target);
                }
                return;
            }
            KeyCode::Tab if key.shift => {
                self.mode = self.mode.next();
                return;
            }
            KeyCode::Escape => {
                self.handle_escape(app);
                return;
            }
            _ => {}
        }
        if self.handle_runtime_key(&key) {
            return;
        }
        match key.code {
            KeyCode::Up => self.move_selection(-1),
            KeyCode::Down => self.move_selection(1),
            KeyCode::PageUp if self.screen == Screen::Session => {
                app.set_selection(None);
                let page = (self.viewport_height / 2).max(4) as isize;
                self.scroll_by(-page);
            }
            KeyCode::PageDown if self.screen == Screen::Session => {
                app.set_selection(None);
                let page = (self.viewport_height / 2).max(4) as isize;
                self.scroll_by(page);
            }
            KeyCode::Tab if self.screen == Screen::Palette => {
                let list = filtered_commands(&self.composer.text);
                if let Some(entry) = list.get(self.selected) {
                    self.composer.set(entry.cmd);
                }
            }
            KeyCode::Enter => self.handle_enter(),
            KeyCode::Char(c @ '1'..='3') if self.screen == Screen::Approval => {
                self.selected = (c as u8 - b'1') as usize;
            }
            _ if matches!(
                self.screen,
                Screen::Welcome
                    | Screen::Session
                    | Screen::Palette
                    | Screen::SubagentSession
                    | Screen::Tasks
            ) =>
            {
                self.handle_composer_key(key)
            }
            _ => {}
        }
    }

    fn handle_runtime_key(&mut self, key: &Key) -> bool {
        let outcome = match self.screen {
            Screen::Model => self.runtime.handle_model_key(key),
            Screen::Question => self.runtime.handle_question_key(key),
            Screen::NetworkApproval => self.runtime.handle_network_key(key),
            Screen::Rewind => self.runtime.handle_rewind_key(key),
            Screen::Resume => self.runtime.handle_resume_key(key),
            Screen::Mcp => self.runtime.handle_mcp_key(key),
            Screen::Status => self.runtime.handle_status_key(key),
            Screen::Tasks => {
                if self.composer.text.is_empty()
                    && matches!(
                        key.code,
                        KeyCode::Up | KeyCode::Down | KeyCode::Char('k' | 'K' | 'c' | 'C')
                    )
                {
                    if let Some(msg) = self.runtime.handle_tasks_key(key) {
                        self.toast = Some(msg);
                    }
                    return true;
                }
                return false;
            }
            _ => return false,
        };
        if let Some(msg) = outcome {
            self.toast = Some(msg);
            if matches!(
                self.screen,
                Screen::Model
                    | Screen::Question
                    | Screen::NetworkApproval
                    | Screen::Rewind
                    | Screen::Resume
            ) {
                self.screen = Screen::Session;
            }
        }
        true
    }

    fn move_selection(&mut self, delta: isize) {
        let len = match self.screen {
            Screen::Approval => APPROVAL_CHOICES.len(),
            Screen::Palette => filtered_commands(&self.composer.text).len(),
            _ => 0,
        };
        if len == 0 {
            return;
        }
        self.selected = (self.selected as isize + delta).rem_euclid(len as isize) as usize;
    }

    fn handle_escape(&mut self, app: dioxus_ink::runtime::App) {
        if self.screen != Screen::Session || !self.is_streaming() {
            if app.selection().is_some() {
                app.set_selection(None);
                return;
            }
        }
        match self.screen {
            Screen::Session if self.is_streaming() => {
                if let Some(turn) = self.turns.last_mut() {
                    turn.stream.finish();
                    turn.cancelled = true;
                }
                self.toast = Some("Turn cancelled via Esc — draft & queue preserved".to_owned());
            }
            Screen::Approval => self.decision = Some("Rejected (Esc)".to_owned()),
            Screen::Palette => {
                self.screen = Screen::Session;
                self.composer.clear();
            }
            Screen::SubagentSession if self.runtime.subagent_running => {
                self.runtime.subagent_running = false;
                self.toast = Some("Stopped subagent — draft preserved".to_owned());
            }
            Screen::Model
            | Screen::Question
            | Screen::NetworkApproval
            | Screen::SubagentSession
            | Screen::Rewind
            | Screen::Resume
            | Screen::Tasks
            | Screen::Mcp
            | Screen::Status => {
                self.screen = Screen::Session;
                self.composer.clear();
            }
            _ => {}
        }
    }

    fn handle_enter(&mut self) {
        match self.screen {
            Screen::Approval => match self.selected {
                0 | 1 => {
                    let msg = if self.selected == 0 {
                        "Approved once · running ./x fixtures"
                    } else {
                        "Saved session rule in nrun policy"
                    };
                    self.decision = Some(msg.to_owned());
                    let mut stream = MarkdownStream::new(APPROVAL_RESULT_MD);
                    stream.step(CHUNK_BYTES * 2);
                    self.turns.push(Turn {
                        prompt: format!("Run `{}`", self.pending_cmd),
                        time: "now",
                        show_sample_tools: false,
                        stream,
                        cancelled: false,
                    });
                    self.auto_follow = true;
                    self.screen = Screen::Session;
                    self.mode = Mode::AcceptEdits;
                    self.toast = Some(msg.to_owned());
                }
                _ => self.decision = Some("Cancelled — waiting for instructions".to_owned()),
            },
            Screen::Palette => {
                let list = filtered_commands(&self.composer.text);
                if let Some(entry) = list.get(self.selected) {
                    self.run_slash_command(entry.cmd);
                }
            }
            Screen::SubagentSession => {
                let prompt = self.composer.text.trim().to_owned();
                if prompt.is_empty() {
                    return;
                }
                if prompt.starts_with('/') {
                    self.run_slash_command(&prompt);
                    return;
                }
                self.composer.clear();
                self.runtime.subagent_notes.push(prompt.clone());
                self.toast = Some(format!("Steered live: {prompt}"));
            }
            Screen::Welcome | Screen::Session | Screen::Tasks => {
                let prompt = self.composer.text.trim().to_owned();
                if prompt.is_empty() {
                    return;
                }
                if prompt.starts_with('/') {
                    self.run_slash_command(&prompt);
                    return;
                }
                self.composer.clear();
                if self.screen == Screen::Session && self.is_streaming() {
                    self.queued.push_back(prompt);
                    self.toast = Some(format!(
                        "Queued prompt ({} waiting — runs when stream finishes)",
                        self.queued.len()
                    ));
                } else {
                    self.start_prompt_turn(prompt);
                }
            }
            _ => {}
        }
    }

    fn run_slash_command(&mut self, cmd: &str) {
        self.composer.clear();
        match cmd {
            "/demo" => {
                let mut stream = MarkdownStream::new(DEMO_STREAM_MD);
                stream.step(CHUNK_BYTES * 2);
                self.turns.push(Turn {
                    prompt: "/demo — stream markdawn elements live".to_owned(),
                    time: "now",
                    show_sample_tools: false,
                    stream,
                    cancelled: false,
                });
                self.auto_follow = true;
                self.screen = Screen::Session;
                self.mode = Mode::AcceptEdits;
                self.toast = None;
            }
            "/plan" => {
                self.screen = Screen::Palette;
                self.composer.set("/");
                self.selected = 0;
            }
            "/approve" => self.switch_screen(Screen::Approval),
            "/model" => self.switch_screen(Screen::Model),
            "/ask" | "/question" => self.switch_screen(Screen::Question),
            "/network" => self.switch_screen(Screen::NetworkApproval),
            "/subagent" => self.switch_screen(Screen::SubagentSession),
            "/rewind" => self.switch_screen(Screen::Rewind),
            "/resume" | "/sessions" => self.switch_screen(Screen::Resume),
            "/tasks" => self.switch_screen(Screen::Tasks),
            "/mcp" => self.switch_screen(Screen::Mcp),
            "/status" => self.switch_screen(Screen::Status),
            "/clear" => {
                let mut fresh = Turn {
                    prompt: "Wire Esc cancellation in the TUI composer so an active nrun turn stops cleanly without dropping queued input, then run ./x test.".to_owned(),
                    time: "20:42",
                    show_sample_tools: true,
                    stream: MarkdownStream::new(SESSION_STREAM_MD),
                    cancelled: false,
                };
                fresh.stream.step(CHUNK_BYTES * 2);
                self.turns = vec![fresh];
                self.scroll_y = 0;
                self.auto_follow = true;
                self.queued.clear();
                self.switch_screen(Screen::Welcome);
            }
            other => self.start_prompt_turn(other.to_owned()),
        }
    }
}

pub(crate) fn build_markdown_response(prompt: &str) -> String {
    if prompt.to_ascii_lowercase().contains("demo")
        || prompt.to_ascii_lowercase().contains("markdown")
    {
        return DEMO_STREAM_MD.to_owned();
    }
    format!(
        "## Bokstav Code Response\n\n\
Received prompt: **\"{prompt}\"** — streaming incremental Markdown blocks through `markdawn::Parser::push_str`.\n\n\
- Parsed live into keyed `CorrelationId` blocks (`provisional` until closed)\n\
- Rendered as native `dioxus-ink` flexbox trees (`column`, `row`, `text`)\n\
- Queue another prompt with **Enter** mid-stream or press **Esc** to cancel\n\n\
```rust\n\
// Incremental markdawn chunk -> keyed Dioxus RSX patch\n\
parser.push_str(chunk, &mut sink)?;\n\
```\n\n\
> [!TIP]\n\
> Try typing `/demo` for tables + task lists, or mention `fixture` to trigger the Bash approval gate.\n"
    )
}

pub(crate) use crate::views::bokstav_markdown_theme;

pub(crate) fn initial_screen() -> Screen {
    std::env::args()
        .nth(1)
        .as_deref()
        .and_then(Screen::from_arg)
        .unwrap_or(Screen::Welcome)
}

pub(crate) fn filtered_commands(query: &str) -> Vec<SlashCommand> {
    let needle = query.trim_start_matches('/');
    if needle.is_empty() {
        return COMMANDS.to_vec();
    }
    let prefix: Vec<_> = COMMANDS
        .iter()
        .copied()
        .filter(|entry| entry.cmd[1..].starts_with(needle))
        .collect();
    if !prefix.is_empty() {
        return prefix;
    }
    let contains: Vec<_> = COMMANDS
        .iter()
        .copied()
        .filter(|entry| entry.cmd[1..].contains(needle))
        .collect();
    if contains.is_empty() {
        COMMANDS.to_vec()
    } else {
        contains
    }
}
