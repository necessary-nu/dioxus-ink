# Host integration and element types

[Inventory and key](README.md) · [Bundled cases](cases.md) · [Headless comparisons](observations.md)

These rows cover behavior around the public functions, members visible through `DOMElement`, and development integrations. Internal field names describe the Ink host. A Dioxus equivalent can preserve the observable behavior with its own data structures. Terminal backend types stay private.

Rust sources include [tree.rs](../../src/tree.rs), [lib.rs](../../src/lib.rs), [runtime.rs](../../src/runtime.rs), [output.rs](../../src/output.rs).

- [Terminal behavior](#terminal-behavior)
- [Element reference shape](#element-reference-shape)
- [Development and testing](#development-and-testing)

## Terminal behavior

Ink 8.0.0 · [ink.js](https://unpkg.com/ink@8.0.0/build/ink.js) · [log-update.js](https://unpkg.com/ink@8.0.0/build/log-update.js) · [line-update.js](https://unpkg.com/ink@8.0.0/build/line-update.js) · [write-synchronized.js](https://unpkg.com/ink@8.0.0/build/write-synchronized.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `Terminal.CI` | CI detection selects non-interactive output by default even on a TTY. CI=false opts out. | `run` and `Options::for_output` check CI and CONTINUOUS_INTEGRATION. Values 0 and false disable each switch. | Mapped | [host-mode](cases.md#host-mode) |
| `Terminal.pipe` | Write permanent items as they arrive. Write final live text at exit. | `Output` and `run` keep piped sessions alive until async work settles or exits, writing each permanent batch on commit and only the final live view on exit without cursor controls. | Mapped | [static](cases.md#static), [pipe](cases.md#pipe) |
| `Terminal.inline` | Keep earlier terminal lines intact while replacing live rows. | `Output::erase` and redraw operate relative to the live region. | Mapped | [inline](cases.md#inline) |
| `Terminal.alternate` | Require interactive output to a TTY. Enter a separate buffer and restore the primary buffer on exit. | `Output` enters only for interactive TTYs. It restores the primary buffer before showing the cursor. | Mapped | [buffers](cases.md#buffers), [alternate](cases.md#alternate) |
| `Terminal.synchronized` | Bracket supported interactive TTY writes with DEC mode 2026. | Interactive TTYs bracket changed frames and live-aware writes. Reader mode also brackets silent commits. Pipes and debug snapshots skip the markers. | Mapped | [sync](cases.md#sync), [reader-live](cases.md#reader-live) |
| `Terminal.unchanged` | Skip output when content and cursor are unchanged and no static lines are pending. | Identical content and cursor with no static additions produce no bytes. | Mapped | [incremental](cases.md#incremental) |
| `Terminal.cursorOnly` | Reposition the cursor even when text stays the same. | Moving the cursor in an incremental frame preserves every row. | Mapped | [incremental](cases.md#incremental) |
| `Terminal.incremental` | Preserve unchanged rows, minimize safe changed-line prefixes and clear obsolete tails. | Changed rows skip matching styled graphemes and erase obsolete tails. Row count changes preserve identical rows. | Mapped | [inline](cases.md#inline), [incremental](cases.md#incremental) |
| `Terminal.viewport` | Handle exact-height and overflowing frames without duplicating scrollback. Rebuild alternate history on a full clear. | `Output` uses natural-height layout, suppresses trailing newlines at or above terminal height, preserves scrollback with `CSI 1;1H` + `CSI J`, and replays alternate permanent history across full clears and resize. | Mapped | [viewport](cases.md#viewport) |
| `Terminal.resize` | Recompute layout on width changes, including narrowing and reflow. | `Renderer::resize` updates size and draws. Verify wrapping across a full viewport. | Mapped | [tty](cases.md#tty) |
| `Terminal.console` | Route console output around the live area with automatic restoration. | `console_log`, `console_info`, `console_debug`, `console_warn`, `console_error`, `console_write`, `ConsoleWriter` and `with_console_sink` route ordinary logging around the active live view when `Options::patch_console` is enabled outside debug mode, and restore the prior console sink before component cleanup. | Mapped | [console](cases.md#console) |
| `Terminal.signal` | Run shutdown cleanup on process exit signals. | `run_with_options` installs Unix signal handlers (`SIGHUP`, `SIGINT`, `SIGQUIT`, `SIGTERM`), runs full teardown and raw-mode restoration, then re-raises with the restored disposition. | Mapped | [cleanup](cases.md#cleanup) |
| `Terminal.cleanup` | Release keyboard modes, cursor, screen, listeners and stream ownership even as output shuts down. | Teardown and `Drop` attempt every mode, listener and stream restoration step independently even after write or raw-mode errors, without duplicate restoration. | Mapped | [tty](cases.md#tty), [kitty](cases.md#kitty), [alternate](cases.md#alternate), [exit](cases.md#exit), [cleanup](cases.md#cleanup) |
| `Terminal.debug` | Append diagnostic snapshots including static history. Bypass normal throttle. | `Output::debug_frame` appends each frame with the current permanent history. Replacing or removing the keyed list resets that history. | Mapped | [debug](cases.md#debug), [debug-updates](cases.md#debug-updates) |

## Element reference shape

Ink 8.0.0 · [dom.js](https://unpkg.com/ink@8.0.0/build/dom.js) · [reconciler.js](https://unpkg.com/ink@8.0.0/build/reconciler.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `DOMElement` | Ref target for Box and the input to measurement. | TerminalTree, NodeId and Node represent the host tree. Use Frame for geometry. | Host | — |
| `DOMElement.nodeName` | Distinguish ink-root, ink-box, ink-text and ink-virtual-text. | `Kind::Document` and `Kind::Element` with tag names. Inline content is flattened. | Host | — |
| `DOMElement.parentNode` | Parent element, absent on the root. | Node.parent holds an optional NodeId. | Host | — |
| `DOMElement.childNodes` | Ordered element and text children. | Node.children holds ordered NodeIds. | Host | — |
| `DOMElement.attributes` | String-keyed scalar attributes. | Node.attributes maps name and namespace to AttributeValue. | Host | — |
| `DOMElement.style` | Computed host style input. | RSX attributes interpreted by style.rs. | Host | — |
| `DOMElement.yogaNode` | Optional Yoga layout node. | Private layout engine nodes. Geometry appears in Frame. | Host | — |
| `DOMElement.internal_transform` | Output transformation callback. | `transform_line` on text runs. | Host | — |
| `DOMElement.internal_accessibility` | Optional role and state metadata as listed in the accessibility chapter. | `aria_role` and `aria_state` in describe. | Host | — |
| `DOMElement.internal_static` | Tag content for separate permanent rendering. | permanent element. | Host | — |
| `DOMElement.isHidden` | Track hidden reconciler subtrees. | VirtualDom mutations and display filtering. No matching flag. | Host | — |
| `DOMElement.isStaticDirty` | Track changes requiring immediate static output. | Output checks pending children on each draw. | Host | — |
| `DOMElement.staticNode` | Root reference to current static subtree. | `TerminalTree::groups` finds permanent subtrees. | Host | — |
| `DOMElement.previousStaticNode` | Track a replaced static subtree. | Output.seen tracks individual item identities. | Host | — |
| `DOMElement.onComputeLayout` | Root layout callback. | Layout runs during draw. | Host | — |
| `DOMElement.onRender` | Root scheduled render callback. | `Renderer::render` processes pending changes. | Host | — |
| `DOMElement.onImmediateRender` | Root immediate paint callback. | Renderer is explicitly driven. | Host | — |
| `DOMElement.onStaticChange` | Notify the host of static subtree changes. | History and seen IDs are maintained by Output. | Host | — |
| `DOMElement.internal_layoutListeners` | Subscribers for reactive layout measurements. | Shared App metrics signal. | Host | — |
| `DOMElement.childNodes.text` | Text children have nodeName #text and a string nodeValue. | `Kind::Text`(String). | Host | — |

## Development and testing

Ink 8.0.0 · [reconciler.js](https://unpkg.com/ink@8.0.0/build/reconciler.js) · [devtools.js](https://unpkg.com/ink@8.0.0/build/devtools.js) · [is-devtools-reachable.js](https://unpkg.com/ink@8.0.0/build/is-devtools-reachable.js)

| Feature | Ink behavior | Dioxus counterpart or gap | Status | Comparisons |
| --- | --- | --- | --- | --- |
| `DEV` | With DEV=true and optional react-devtools-core installed, connect to React DevTools when available. | No TUI inspector integration. The equivalent developer experience would use Dioxus tooling. | Host | — |
| `Testing` | Ink documents ink-testing-library separately for test rendering, input and frame inspection. | For Rust tests, drive Renderer with a writer, feed Input, resize and tick, and inspect Frame or emitted bytes. | Host | [keys](cases.md#keys), [clock](cases.md#clock), [tty](cases.md#tty) |
| `Composition` | Build application components with React hooks, context, keys, fragments and conditional children. | Use Dioxus components, hooks, signals, contexts, keyed RSX and VirtualDom updates. | Host | [components](cases.md#components), [focus](cases.md#focus), [static](cases.md#static) |
