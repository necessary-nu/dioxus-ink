# Headless comparisons

[Inventory](README.md) · [Bundled cases](cases.md) · [Replay these inputs](#replay)

At `0a44e7d`, **12 of 124 inputs produced different strings**. These are additional examples outside the bundled suite. Each line compares [Ink 8.0.0](https://unpkg.com/ink@8.0.0/build/render-to-string.js) with [render_to_string](../../src/layout.rs#L10). The table records the strings after NFC normalization. Spaces, final line breaks and escape sequences matter. “Same” means equal for this one input. An equal string can hide different layout metrics or internal styles.

Read each JSON array as `[component, props, ...children]`. Strings are literal text. On the Rust side `Box` becomes `row`, other tags become lowercase, and properties use snake case. The uppercase transform is a function applied to its line. Runs S001–S119 use `NO_COLOR=1`. S120–S124 are five focused examples with `FORCE_COLOR=1`, including a working top-level transform as a control.

## Dimensions and flex sizing

| ID | Input | Columns | Tree | Ink | Dioxus |
| --- | --- | ---: | --- | --- | --- |
| <a name="s001"></a>S001 | `Box.width` | 12 | `["Box",{},["Box",{"width":5},["Text",{},"A"]],["Text",{},"B"]]` | `"A    B"` | Same |
| <a name="s002"></a>S002 | `Box.height` | 12 | `["Box",{},["Box",{"height":3},["Text",{},"A"]],["Text",{},"B"]]` | `"AB\n\n"` | Same |
| <a name="s003"></a>S003 | `Box.minWidth` | 12 | `["Box",{},["Box",{"minWidth":4},["Text",{},"A"]],["Text",{},"B"]]` | `"A   B"` | Same |
| <a name="s004"></a>S004 | `Box.minHeight` | 12 | `["Box",{},["Box",{"minHeight":4},["Text",{},"A"]],["Text",{},"B"]]` | `"AB\n\n\n"` | Same |
| <a name="s005"></a>S005 | `Box.maxWidth` | 12 | `["Box",{},["Box",{"maxWidth":4},["Text",{},"hello world"]],["Text",{},"B"]]` | `"hellB\no wo\nrld"` | Same |
| <a name="s006"></a>S006 | `Box.maxHeight` | 12 | `["Box",{},["Box",{"maxHeight":2},["Text",{},"a\nb\nc\nd"]],["Text",{},"B"]]` | `"aB\nb"` | Same |
| <a name="s007"></a>S007 | `Box.aspectRatio` | 12 | `["Box",{},["Box",{"aspectRatio":2,"width":6},["Text",{},"A"]],["Text",{},"B"]]` | `"A     B\n\n"` | Same |
| <a name="s008"></a>S008 | `Box.flexGrow` | 12 | `["Box",{},["Box",{"flexGrow":1},["Text",{},"A"]],["Text",{},"B"]]` | `"A          B"` | Same |
| <a name="s009"></a>**S009** | `Box.flexShrink` | 6 | `["Box",{},["Box",{"flexShrink":0,"width":8},["Text",{},"A"]],["Text",{},"B"]]` | `"A     B"` | `"A"` |
| <a name="s010"></a>S010 | `Box.flexBasis` | 12 | `["Box",{},["Box",{"flexBasis":5},["Text",{},"A"]],["Text",{},"B"]]` | `"A    B"` | Same |
| <a name="s011"></a>S011 | `Box.display` | 12 | `["Box",{},["Box",{"display":"none"},["Text",{},"A"]],["Text",{},"B"]]` | `"B"` | Same |
| <a name="s012"></a>S012 | `Box.width.percent` | 12 | `["Box",{"height":6,"flexDirection":"row"},["Box",{"width":"50%","overflow":"hidden"},["Text",{},"A"]],["Text",{},"B"]]` | `"A     B\n\n\n\n\n"` | Same |
| <a name="s013"></a>S013 | `Box.height.percent` | 12 | `["Box",{"height":6,"flexDirection":"column"},["Box",{"height":"50%","overflow":"hidden"},["Text",{},"A"]],["Text",{},"B"]]` | `"A\n\n\nB\n\n"` | Same |
| <a name="s014"></a>S014 | `Box.minHeight.percent` | 12 | `["Box",{"height":6,"flexDirection":"column"},["Box",{"minHeight":"50%","overflow":"hidden"},["Text",{},"A"]],["Text",{},"B"]]` | `"A\n\n\nB\n\n"` | Same |
| <a name="s015"></a>S015 | `Box.maxHeight.percent` | 12 | `["Box",{"height":6,"flexDirection":"column"},["Box",{"maxHeight":"50%","overflow":"hidden"},["Text",{},"q\nr\ns\nt\nu"]],["Text",{},"B"]]` | `"q\nr\ns\nB\n\n"` | Same |
| <a name="s016"></a>S016 | `Box.flexBasis.percent` | 12 | `["Box",{"height":6,"flexDirection":"row"},["Box",{"flexBasis":"50%","overflow":"hidden"},["Text",{},"A"]],["Text",{},"B"]]` | `"A     B\n\n\n\n\n"` | Same |

## Padding, margins and gaps

| ID | Input | Columns | Tree | Ink | Dioxus |
| --- | --- | ---: | --- | --- | --- |
| <a name="s017"></a>S017 | `Box.padding` | 16 | `["Box",{"borderStyle":"single"},["Box",{"padding":1,"borderStyle":"round"},["Text",{},"A"]],["Text",{},"B"]]` | `"┌──────────────┐\n│╭───╮B        │\n││   │         │\n││ A │         │\n││   │         │\n│╰───╯         │\n└──────────────┘"` | Same |
| <a name="s018"></a>S018 | `Box.paddingX` | 16 | `["Box",{"borderStyle":"single"},["Box",{"paddingX":1,"borderStyle":"round"},["Text",{},"A"]],["Text",{},"B"]]` | `"┌──────────────┐\n│╭───╮B        │\n││ A │         │\n│╰───╯         │\n└──────────────┘"` | Same |
| <a name="s019"></a>S019 | `Box.paddingY` | 16 | `["Box",{"borderStyle":"single"},["Box",{"paddingY":1,"borderStyle":"round"},["Text",{},"A"]],["Text",{},"B"]]` | `"┌──────────────┐\n│╭─╮B          │\n││ │           │\n││A│           │\n││ │           │\n│╰─╯           │\n└──────────────┘"` | Same |
| <a name="s020"></a>S020 | `Box.paddingLeft` | 16 | `["Box",{"borderStyle":"single"},["Box",{"paddingLeft":1,"borderStyle":"round"},["Text",{},"A"]],["Text",{},"B"]]` | `"┌──────────────┐\n│╭──╮B         │\n││ A│          │\n│╰──╯          │\n└──────────────┘"` | Same |
| <a name="s021"></a>S021 | `Box.paddingRight` | 16 | `["Box",{"borderStyle":"single"},["Box",{"paddingRight":1,"borderStyle":"round"},["Text",{},"A"]],["Text",{},"B"]]` | `"┌──────────────┐\n│╭──╮B         │\n││A │          │\n│╰──╯          │\n└──────────────┘"` | Same |
| <a name="s022"></a>S022 | `Box.paddingTop` | 16 | `["Box",{"borderStyle":"single"},["Box",{"paddingTop":1,"borderStyle":"round"},["Text",{},"A"]],["Text",{},"B"]]` | `"┌──────────────┐\n│╭─╮B          │\n││ │           │\n││A│           │\n│╰─╯           │\n└──────────────┘"` | Same |
| <a name="s023"></a>S023 | `Box.paddingBottom` | 16 | `["Box",{"borderStyle":"single"},["Box",{"paddingBottom":1,"borderStyle":"round"},["Text",{},"A"]],["Text",{},"B"]]` | `"┌──────────────┐\n│╭─╮B          │\n││A│           │\n││ │           │\n│╰─╯           │\n└──────────────┘"` | Same |
| <a name="s024"></a>S024 | `Box.margin` | 16 | `["Box",{"borderStyle":"single"},["Box",{"margin":1,"borderStyle":"round"},["Text",{},"A"]],["Text",{},"B"]]` | `"┌──────────────┐\n│     B        │\n│ ╭─╮          │\n│ │A│          │\n│ ╰─╯          │\n│              │\n└──────────────┘"` | Same |
| <a name="s025"></a>S025 | `Box.marginX` | 16 | `["Box",{"borderStyle":"single"},["Box",{"marginX":1,"borderStyle":"round"},["Text",{},"A"]],["Text",{},"B"]]` | `"┌──────────────┐\n│ ╭─╮ B        │\n│ │A│          │\n│ ╰─╯          │\n└──────────────┘"` | Same |
| <a name="s026"></a>S026 | `Box.marginY` | 16 | `["Box",{"borderStyle":"single"},["Box",{"marginY":1,"borderStyle":"round"},["Text",{},"A"]],["Text",{},"B"]]` | `"┌──────────────┐\n│   B          │\n│╭─╮           │\n││A│           │\n│╰─╯           │\n│              │\n└──────────────┘"` | Same |
| <a name="s027"></a>S027 | `Box.marginLeft` | 16 | `["Box",{"borderStyle":"single"},["Box",{"marginLeft":1,"borderStyle":"round"},["Text",{},"A"]],["Text",{},"B"]]` | `"┌──────────────┐\n│ ╭─╮B         │\n│ │A│          │\n│ ╰─╯          │\n└──────────────┘"` | Same |
| <a name="s028"></a>S028 | `Box.marginRight` | 16 | `["Box",{"borderStyle":"single"},["Box",{"marginRight":1,"borderStyle":"round"},["Text",{},"A"]],["Text",{},"B"]]` | `"┌──────────────┐\n│╭─╮ B         │\n││A│           │\n│╰─╯           │\n└──────────────┘"` | Same |
| <a name="s029"></a>S029 | `Box.marginTop` | 16 | `["Box",{"borderStyle":"single"},["Box",{"marginTop":1,"borderStyle":"round"},["Text",{},"A"]],["Text",{},"B"]]` | `"┌──────────────┐\n│   B          │\n│╭─╮           │\n││A│           │\n│╰─╯           │\n└──────────────┘"` | Same |
| <a name="s030"></a>S030 | `Box.marginBottom` | 16 | `["Box",{"borderStyle":"single"},["Box",{"marginBottom":1,"borderStyle":"round"},["Text",{},"A"]],["Text",{},"B"]]` | `"┌──────────────┐\n│╭─╮B          │\n││A│           │\n│╰─╯           │\n│              │\n└──────────────┘"` | Same |
| <a name="s031"></a>S031 | `Box.gap` | 16 | `["Box",{"width":7,"flexWrap":"wrap","gap":2},["Box",{"width":2},["Text",{},"A"]],["Box",{"width":2},["Text",{},"B"]],["Box",{"width":2},["Text",{},"C"]]]` | `"A   B\n\n\nC"` | Same |
| <a name="s032"></a>S032 | `Box.columnGap` | 16 | `["Box",{"width":7,"flexWrap":"wrap","columnGap":2},["Box",{"width":2},["Text",{},"A"]],["Box",{"width":2},["Text",{},"B"]],["Box",{"width":2},["Text",{},"C"]]]` | `"A   B\nC"` | Same |
| <a name="s033"></a>S033 | `Box.rowGap` | 16 | `["Box",{"width":7,"flexWrap":"wrap","rowGap":2},["Box",{"width":2},["Text",{},"A"]],["Box",{"width":2},["Text",{},"B"]],["Box",{"width":2},["Text",{},"C"]]]` | `"A B C"` | Same |

## Direction, wrapping and alignment

| ID | Input | Columns | Tree | Ink | Dioxus |
| --- | --- | ---: | --- | --- | --- |
| <a name="s034"></a>S034 | `Box.flexDirection.row` | 12 | `["Box",{"flexDirection":"row","height":6,"borderStyle":"single"},["Text",{},"A"],["Text",{},"B\nb"]]` | `"┌──────────┐\n│AB        │\n│ b        │\n│          │\n│          │\n└──────────┘"` | Same |
| <a name="s035"></a>S035 | `Box.flexDirection.column` | 12 | `["Box",{"flexDirection":"column","height":6,"borderStyle":"single"},["Text",{},"A"],["Text",{},"B\nb"]]` | `"┌──────────┐\n│A         │\n│B         │\n│b         │\n│          │\n└──────────┘"` | Same |
| <a name="s036"></a>S036 | `Box.flexDirection.row-reverse` | 12 | `["Box",{"flexDirection":"row-reverse","height":6,"borderStyle":"single"},["Text",{},"A"],["Text",{},"B\nb"]]` | `"┌──────────┐\n│        BA│\n│        b │\n│          │\n│          │\n└──────────┘"` | Same |
| <a name="s037"></a>S037 | `Box.flexDirection.column-reverse` | 12 | `["Box",{"flexDirection":"column-reverse","height":6,"borderStyle":"single"},["Text",{},"A"],["Text",{},"B\nb"]]` | `"┌──────────┐\n│          │\n│B         │\n│b         │\n│A         │\n└──────────┘"` | Same |
| <a name="s038"></a>S038 | `Box.flexWrap.nowrap` | 12 | `["Box",{"flexWrap":"nowrap","height":8,"borderStyle":"single","width":9},["Box",{"width":3},["Text",{},"A"]],["Box",{"width":3},["Text",{},"B"]],["Box",{"width":3},["Text",{},"C"]]]` | `"┌───────┐\n│A B  C │\n│       │\n│       │\n│       │\n│       │\n│       │\n└───────┘"` | Same |
| <a name="s039"></a>S039 | `Box.flexWrap.wrap` | 12 | `["Box",{"flexWrap":"wrap","height":8,"borderStyle":"single","width":9},["Box",{"width":3},["Text",{},"A"]],["Box",{"width":3},["Text",{},"B"]],["Box",{"width":3},["Text",{},"C"]]]` | `"┌───────┐\n│A  B   │\n│C      │\n│       │\n│       │\n│       │\n│       │\n└───────┘"` | Same |
| <a name="s040"></a>S040 | `Box.flexWrap.wrap-reverse` | 12 | `["Box",{"flexWrap":"wrap-reverse","height":8,"borderStyle":"single","width":9},["Box",{"width":3},["Text",{},"A"]],["Box",{"width":3},["Text",{},"B"]],["Box",{"width":3},["Text",{},"C"]]]` | `"┌───────┐\n│       │\n│       │\n│       │\n│       │\n│C      │\n│A  B   │\n└───────┘"` | Same |
| <a name="s041"></a>S041 | `Box.alignItems.flex-start` | 12 | `["Box",{"alignItems":"flex-start","height":6,"borderStyle":"single"},["Text",{},"A"],["Text",{},"B\nb"]]` | `"┌──────────┐\n│AB        │\n│ b        │\n│          │\n│          │\n└──────────┘"` | Same |
| <a name="s042"></a>S042 | `Box.alignItems.center` | 12 | `["Box",{"alignItems":"center","height":6,"borderStyle":"single"},["Text",{},"A"],["Text",{},"B\nb"]]` | `"┌──────────┐\n│          │\n│AB        │\n│ b        │\n│          │\n└──────────┘"` | Same |
| <a name="s043"></a>S043 | `Box.alignItems.flex-end` | 12 | `["Box",{"alignItems":"flex-end","height":6,"borderStyle":"single"},["Text",{},"A"],["Text",{},"B\nb"]]` | `"┌──────────┐\n│          │\n│          │\n│ B        │\n│Ab        │\n└──────────┘"` | Same |
| <a name="s044"></a>S044 | `Box.alignItems.stretch` | 12 | `["Box",{"alignItems":"stretch","height":6,"borderStyle":"single"},["Text",{},"A"],["Text",{},"B\nb"]]` | `"┌──────────┐\n│AB        │\n│ b        │\n│          │\n│          │\n└──────────┘"` | Same |
| <a name="s045"></a>S045 | `Box.alignItems.baseline` | 12 | `["Box",{"alignItems":"baseline","height":6,"borderStyle":"single"},["Text",{},"A"],["Text",{},"B\nb"]]` | `"┌──────────┐\n│ B        │\n│Ab        │\n│          │\n│          │\n└──────────┘"` | Same |
| <a name="s046"></a>S046 | `Box.alignSelf.flex-start` | 12 | `["Box",{"height":6,"borderStyle":"single","alignItems":"flex-end"},["Box",{"alignSelf":"flex-start"},["Text",{},"A"]],["Text",{},"B\nb"]]` | `"┌──────────┐\n│A         │\n│          │\n│ B        │\n│ b        │\n└──────────┘"` | Same |
| <a name="s047"></a>S047 | `Box.alignSelf.center` | 12 | `["Box",{"height":6,"borderStyle":"single","alignItems":"flex-end"},["Box",{"alignSelf":"center"},["Text",{},"A"]],["Text",{},"B\nb"]]` | `"┌──────────┐\n│          │\n│          │\n│AB        │\n│ b        │\n└──────────┘"` | Same |
| <a name="s048"></a>S048 | `Box.alignSelf.flex-end` | 12 | `["Box",{"height":6,"borderStyle":"single","alignItems":"flex-end"},["Box",{"alignSelf":"flex-end"},["Text",{},"A"]],["Text",{},"B\nb"]]` | `"┌──────────┐\n│          │\n│          │\n│ B        │\n│Ab        │\n└──────────┘"` | Same |
| <a name="s049"></a>S049 | `Box.alignSelf.auto` | 12 | `["Box",{"height":6,"borderStyle":"single","alignItems":"flex-end"},["Box",{"alignSelf":"auto"},["Text",{},"A"]],["Text",{},"B\nb"]]` | `"┌──────────┐\n│          │\n│          │\n│ B        │\n│Ab        │\n└──────────┘"` | Same |
| <a name="s050"></a>S050 | `Box.alignSelf.stretch` | 12 | `["Box",{"height":6,"borderStyle":"single","alignItems":"flex-end"},["Box",{"alignSelf":"stretch"},["Text",{},"A"]],["Text",{},"B\nb"]]` | `"┌──────────┐\n│A         │\n│          │\n│ B        │\n│ b        │\n└──────────┘"` | Same |
| <a name="s051"></a>**S051** | `Box.alignSelf.baseline` | 12 | `["Box",{"height":6,"borderStyle":"single","alignItems":"flex-end"},["Box",{"alignSelf":"baseline"},["Text",{},"A"]],["Text",{},"B\nb"]]` | `"┌──────────┐\n│AB        │\n│ b        │\n│          │\n│          │\n└──────────┘"` | `"┌──────────┐\n│A         │\n│          │\n│ B        │\n│ b        │\n└──────────┘"` |
| <a name="s052"></a>S052 | `Box.justifyContent.flex-start` | 12 | `["Box",{"justifyContent":"flex-start","height":6,"borderStyle":"single"},["Text",{},"A"],["Text",{},"B\nb"]]` | `"┌──────────┐\n│AB        │\n│ b        │\n│          │\n│          │\n└──────────┘"` | Same |
| <a name="s053"></a>S053 | `Box.justifyContent.center` | 12 | `["Box",{"justifyContent":"center","height":6,"borderStyle":"single"},["Text",{},"A"],["Text",{},"B\nb"]]` | `"┌──────────┐\n│    AB    │\n│     b    │\n│          │\n│          │\n└──────────┘"` | Same |
| <a name="s054"></a>S054 | `Box.justifyContent.flex-end` | 12 | `["Box",{"justifyContent":"flex-end","height":6,"borderStyle":"single"},["Text",{},"A"],["Text",{},"B\nb"]]` | `"┌──────────┐\n│        AB│\n│         b│\n│          │\n│          │\n└──────────┘"` | Same |
| <a name="s055"></a>S055 | `Box.justifyContent.space-between` | 12 | `["Box",{"justifyContent":"space-between","height":6,"borderStyle":"single"},["Text",{},"A"],["Text",{},"B\nb"]]` | `"┌──────────┐\n│A        B│\n│         b│\n│          │\n│          │\n└──────────┘"` | Same |
| <a name="s056"></a>S056 | `Box.justifyContent.space-around` | 12 | `["Box",{"justifyContent":"space-around","height":6,"borderStyle":"single"},["Text",{},"A"],["Text",{},"B\nb"]]` | `"┌──────────┐\n│  A    B  │\n│       b  │\n│          │\n│          │\n└──────────┘"` | Same |
| <a name="s057"></a>S057 | `Box.justifyContent.space-evenly` | 12 | `["Box",{"justifyContent":"space-evenly","height":6,"borderStyle":"single"},["Text",{},"A"],["Text",{},"B\nb"]]` | `"┌──────────┐\n│  A   B   │\n│      b   │\n│          │\n│          │\n└──────────┘"` | Same |

## Line distribution and positioning

| ID | Input | Columns | Tree | Ink | Dioxus |
| --- | --- | ---: | --- | --- | --- |
| <a name="s058"></a>S058 | `Box.alignContent.flex-start` | 12 | `["Box",{"alignContent":"flex-start","height":8,"borderStyle":"single","width":9,"flexWrap":"wrap"},["Box",{"width":3},["Text",{},"A"]],["Box",{"width":3},["Text",{},"B"]],["Box",{"width":3},["Text",{},"C"]]]` | `"┌───────┐\n│A  B   │\n│C      │\n│       │\n│       │\n│       │\n│       │\n└───────┘"` | Same |
| <a name="s059"></a>S059 | `Box.alignContent.flex-end` | 12 | `["Box",{"alignContent":"flex-end","height":8,"borderStyle":"single","width":9,"flexWrap":"wrap"},["Box",{"width":3},["Text",{},"A"]],["Box",{"width":3},["Text",{},"B"]],["Box",{"width":3},["Text",{},"C"]]]` | `"┌───────┐\n│       │\n│       │\n│       │\n│       │\n│A  B   │\n│C      │\n└───────┘"` | Same |
| <a name="s060"></a>S060 | `Box.alignContent.center` | 12 | `["Box",{"alignContent":"center","height":8,"borderStyle":"single","width":9,"flexWrap":"wrap"},["Box",{"width":3},["Text",{},"A"]],["Box",{"width":3},["Text",{},"B"]],["Box",{"width":3},["Text",{},"C"]]]` | `"┌───────┐\n│       │\n│       │\n│A  B   │\n│C      │\n│       │\n│       │\n└───────┘"` | Same |
| <a name="s061"></a>S061 | `Box.alignContent.stretch` | 12 | `["Box",{"alignContent":"stretch","height":8,"borderStyle":"single","width":9,"flexWrap":"wrap"},["Box",{"width":3},["Text",{},"A"]],["Box",{"width":3},["Text",{},"B"]],["Box",{"width":3},["Text",{},"C"]]]` | `"┌───────┐\n│A  B   │\n│       │\n│       │\n│C      │\n│       │\n│       │\n└───────┘"` | Same |
| <a name="s062"></a>S062 | `Box.alignContent.space-between` | 12 | `["Box",{"alignContent":"space-between","height":8,"borderStyle":"single","width":9,"flexWrap":"wrap"},["Box",{"width":3},["Text",{},"A"]],["Box",{"width":3},["Text",{},"B"]],["Box",{"width":3},["Text",{},"C"]]]` | `"┌───────┐\n│A  B   │\n│       │\n│       │\n│       │\n│       │\n│C      │\n└───────┘"` | Same |
| <a name="s063"></a>S063 | `Box.alignContent.space-around` | 12 | `["Box",{"alignContent":"space-around","height":8,"borderStyle":"single","width":9,"flexWrap":"wrap"},["Box",{"width":3},["Text",{},"A"]],["Box",{"width":3},["Text",{},"B"]],["Box",{"width":3},["Text",{},"C"]]]` | `"┌───────┐\n│       │\n│A  B   │\n│       │\n│       │\n│C      │\n│       │\n└───────┘"` | Same |
| <a name="s064"></a>S064 | `Box.alignContent.space-evenly` | 12 | `["Box",{"alignContent":"space-evenly","height":8,"borderStyle":"single","width":9,"flexWrap":"wrap"},["Box",{"width":3},["Text",{},"A"]],["Box",{"width":3},["Text",{},"B"]],["Box",{"width":3},["Text",{},"C"]]]` | `"┌───────┐\n│       │\n│A  B   │\n│       │\n│       │\n│C      │\n│       │\n└───────┘"` | Same |
| <a name="s065"></a>**S065** | `Box.position.relative` | 16 | `["Box",{"height":4},["Text",{},"A"],["Box",{"position":"relative","top":1,"left":1},["Text",{},"B"]],["Text",{},"Z"]]` | `"A Z\n  B\n\n"` | `"ABZ\n\n\n"` |
| <a name="s066"></a>S066 | `Box.position.absolute` | 16 | `["Box",{"height":4},["Text",{},"A"],["Box",{"position":"absolute","top":1,"left":1},["Text",{},"B"]],["Text",{},"Z"]]` | `"AZ\n B\n\n"` | Same |
| <a name="s067"></a>S067 | `Box.position.static` | 16 | `["Box",{"height":4},["Text",{},"A"],["Box",{"position":"static","top":1,"left":1},["Text",{},"B"]],["Text",{},"Z"]]` | `"ABZ\n\n\n"` | Same |
| <a name="s068"></a>**S068** | `Box.left` | 12 | `["Box",{"height":6,"borderStyle":"single"},["Box",{"position":"absolute","left":1},["Text",{},"A"]]]` | `"┌──────────┐\n│ A        │\n│          │\n│          │\n│          │\n└──────────┘"` | `"┌──────────┐\n│A         │\n│          │\n│          │\n│          │\n└──────────┘"` |
| <a name="s069"></a>S069 | `Box.left.percent` | 12 | `["Box",{"height":6,"borderStyle":"single"},["Box",{"position":"absolute","left":"50%"},["Text",{},"A"]]]` | `"┌──────────┐\n│     A    │\n│          │\n│          │\n│          │\n└──────────┘"` | Same |
| <a name="s070"></a>**S070** | `Box.right` | 12 | `["Box",{"height":6,"borderStyle":"single"},["Box",{"position":"absolute","right":1},["Text",{},"A"]]]` | `"┌──────────┐\n│        A │\n│          │\n│          │\n│          │\n└──────────┘"` | `"┌──────────┐\n│         A│\n│          │\n│          │\n│          │\n└──────────┘"` |
| <a name="s071"></a>S071 | `Box.right.percent` | 12 | `["Box",{"height":6,"borderStyle":"single"},["Box",{"position":"absolute","right":"50%"},["Text",{},"A"]]]` | `"┌──────────┐\n│    A     │\n│          │\n│          │\n│          │\n└──────────┘"` | Same |
| <a name="s072"></a>**S072** | `Box.top` | 12 | `["Box",{"height":6,"borderStyle":"single"},["Box",{"position":"absolute","top":1},["Text",{},"A"]]]` | `"┌──────────┐\n│          │\n│A         │\n│          │\n│          │\n└──────────┘"` | `"┌──────────┐\n│A         │\n│          │\n│          │\n│          │\n└──────────┘"` |
| <a name="s073"></a>S073 | `Box.top.percent` | 12 | `["Box",{"height":6,"borderStyle":"single"},["Box",{"position":"absolute","top":"50%"},["Text",{},"A"]]]` | `"┌──────────┐\n│          │\n│          │\n│A         │\n│          │\n└──────────┘"` | Same |
| <a name="s074"></a>**S074** | `Box.bottom` | 12 | `["Box",{"height":6,"borderStyle":"single"},["Box",{"position":"absolute","bottom":1},["Text",{},"A"]]]` | `"┌──────────┐\n│          │\n│          │\n│A         │\n│          │\n└──────────┘"` | `"┌──────────┐\n│          │\n│          │\n│          │\n│A         │\n└──────────┘"` |
| <a name="s075"></a>S075 | `Box.bottom.percent` | 12 | `["Box",{"height":6,"borderStyle":"single"},["Box",{"position":"absolute","bottom":"50%"},["Text",{},"A"]]]` | `"┌──────────┐\n│          │\n│A         │\n│          │\n│          │\n└──────────┘"` | Same |

## Clipping, offsets and borders

| ID | Input | Columns | Tree | Ink | Dioxus |
| --- | --- | ---: | --- | --- | --- |
| <a name="s076"></a>S076 | `Box.overflow.visible` | 16 | `["Box",{"height":4},["Box",{"height":2,"width":3,"overflow":"visible"},["Box",{"width":6,"height":3,"flexShrink":0},["Text",{},"abcdef\nABCDEF\n123456"]]]]` | `"abcdef\nABCDEF\n123456\n"` | Same |
| <a name="s077"></a>S077 | `Box.overflow.hidden` | 16 | `["Box",{"height":4},["Box",{"height":2,"width":3,"overflow":"hidden"},["Box",{"width":6,"height":3,"flexShrink":0},["Text",{},"abcdef\nABCDEF\n123456"]]]]` | `"abc\nABC\n\n"` | Same |
| <a name="s078"></a>S078 | `Box.overflowX.visible` | 16 | `["Box",{"height":4},["Box",{"height":2,"width":3,"overflowX":"visible"},["Box",{"width":6,"height":3,"flexShrink":0},["Text",{},"abcdef\nABCDEF\n123456"]]]]` | `"abcdef\nABCDEF\n123456\n"` | Same |
| <a name="s079"></a>S079 | `Box.overflowX.hidden` | 16 | `["Box",{"height":4},["Box",{"height":2,"width":3,"overflowX":"hidden"},["Box",{"width":6,"height":3,"flexShrink":0},["Text",{},"abcdef\nABCDEF\n123456"]]]]` | `"abc\nABC\n123\n"` | Same |
| <a name="s080"></a>S080 | `Box.overflowY.visible` | 16 | `["Box",{"height":4},["Box",{"height":2,"width":3,"overflowY":"visible"},["Box",{"width":6,"height":3,"flexShrink":0},["Text",{},"abcdef\nABCDEF\n123456"]]]]` | `"abcdef\nABCDEF\n123456\n"` | Same |
| <a name="s081"></a>S081 | `Box.overflowY.hidden` | 16 | `["Box",{"height":4},["Box",{"height":2,"width":3,"overflowY":"hidden"},["Box",{"width":6,"height":3,"flexShrink":0},["Text",{},"abcdef\nABCDEF\n123456"]]]]` | `"abcdef\nABCDEF\n\n"` | Same |
| <a name="s082"></a>S082 | `Box.contentOffsetX` | 16 | `["Box",{"height":4},["Box",{"height":2,"width":3,"contentOffsetX":1,"overflow":"hidden"},["Box",{"width":6,"height":3,"flexShrink":0},["Text",{},"abcdef\nABCDEF\n123456"]]]]` | `"bcd\nBCD\n\n"` | Same |
| <a name="s083"></a>S083 | `Box.contentOffsetY` | 16 | `["Box",{"height":4},["Box",{"height":2,"width":3,"contentOffsetY":1,"overflow":"hidden"},["Box",{"width":6,"height":3,"flexShrink":0},["Text",{},"abcdef\nABCDEF\n123456"]]]]` | `"ABC\n123\n\n"` | Same |
| <a name="s084"></a>S084 | `Box.borderTop` | 7 | `["Box",{"borderStyle":"single","borderTop":false},["Text",{},"A"]]` | `"│A    │\n└─────┘"` | Same |
| <a name="s085"></a>S085 | `Box.borderBottom` | 7 | `["Box",{"borderStyle":"single","borderBottom":false},["Text",{},"A"]]` | `"┌─────┐\n│A    │"` | Same |
| <a name="s086"></a>S086 | `Box.borderLeft` | 7 | `["Box",{"borderStyle":"single","borderLeft":false},["Text",{},"A"]]` | `"──────┐\nA     │\n──────┘"` | Same |
| <a name="s087"></a>S087 | `Box.borderRight` | 7 | `["Box",{"borderStyle":"single","borderRight":false},["Text",{},"A"]]` | `"┌──────\n│A\n└──────"` | Same |
| <a name="s088"></a>S088 | `Box.borderStyle.single` | 7 | `["Box",{"borderStyle":"single"},["Text",{},"A"]]` | `"┌─────┐\n│A    │\n└─────┘"` | Same |
| <a name="s089"></a>S089 | `Box.borderStyle.round` | 7 | `["Box",{"borderStyle":"round"},["Text",{},"A"]]` | `"╭─────╮\n│A    │\n╰─────╯"` | Same |
| <a name="s090"></a>S090 | `Box.borderStyle.double` | 7 | `["Box",{"borderStyle":"double"},["Text",{},"A"]]` | `"╔═════╗\n║A    ║\n╚═════╝"` | Same |
| <a name="s091"></a>S091 | `Box.borderStyle.bold` | 7 | `["Box",{"borderStyle":"bold"},["Text",{},"A"]]` | `"┏━━━━━┓\n┃A    ┃\n┗━━━━━┛"` | Same |
| <a name="s092"></a>S092 | `Box.borderStyle.singleDouble` | 7 | `["Box",{"borderStyle":"singleDouble"},["Text",{},"A"]]` | `"╓─────╖\n║A    ║\n╙─────╜"` | Same |
| <a name="s093"></a>S093 | `Box.borderStyle.doubleSingle` | 7 | `["Box",{"borderStyle":"doubleSingle"},["Text",{},"A"]]` | `"╒═════╕\n│A    │\n╘═════╛"` | Same |
| <a name="s094"></a>S094 | `Box.borderStyle.classic` | 7 | `["Box",{"borderStyle":"classic"},["Text",{},"A"]]` | `"+-----+\n\u007cA    \u007c\n+-----+"` | Same |
| <a name="s095"></a>S095 | `Box.borderStyle.arrow` | 7 | `["Box",{"borderStyle":"arrow"},["Text",{},"A"]]` | `"↘↓↓↓↓↓↙\n→A    ←\n↗↑↑↑↑↑↖"` | Same |

## Text and composition

| ID | Input | Columns | Tree | Ink | Dioxus |
| --- | --- | ---: | --- | --- | --- |
| <a name="s096"></a>S096 | `Text.wrap.wrap` | 5 | `["Text",{"wrap":"wrap"},"hello world\n12界567"]` | `"hello\n\nworld\n12界5\n67"` | Same |
| <a name="s097"></a>S097 | `Text.wrap.hard` | 5 | `["Text",{"wrap":"hard"},"hello world\n12界567"]` | `"hello\n worl\nd\n12界5\n67"` | Same |
| <a name="s098"></a>S098 | `Text.wrap.truncate` | 5 | `["Text",{"wrap":"truncate"},"hello world\n12界567"]` | `"hell…\n12界…"` | Same |
| <a name="s099"></a>S099 | `Text.wrap.truncate-end` | 5 | `["Text",{"wrap":"truncate-end"},"hello world\n12界567"]` | `"hell…\n12界…"` | Same |
| <a name="s100"></a>S100 | `Text.wrap.truncate-start` | 5 | `["Text",{"wrap":"truncate-start"},"hello world\n12界567"]` | `"…orld\n…567"` | Same |
| <a name="s101"></a>S101 | `Text.wrap.truncate-middle` | 5 | `["Text",{"wrap":"truncate-middle"},"hello world\n12界567"]` | `"he…ld\n12…67"` | Same |
| <a name="s102"></a>**S102** | `Text.wide` | 1 | `["Text",{},"a界b"]` | `"a\n界\nb"` | `"a\n\nb"` |
| <a name="s103"></a>S103 | `Text.combining` | 4 | `["Text",{},"élève"]` | `"élèv\ne"` | Same |
| <a name="s104"></a>S104 | `Text.emoji` | 3 | `["Text",{},"a👩‍💻b"]` | `"a👩‍💻\nb"` | Same |
| <a name="s105"></a>S105 | `Text.tab` | 16 | `["Text",{},"a\tb"]` | `"a       b"` | Same |
| <a name="s106"></a>S106 | `Text.lines` | 16 | `["Text",{},"a\r\nb"]` | `"a\nb"` | Same |
| <a name="s107"></a>S107 | `Text.controls` | 16 | `["Text",{},"ab\u0007c"]` | `"abc"` | Same |
| <a name="s108"></a>S108 | `Text.space` | 5 | `["Text",{},"  word  "]` | `"\nword\n"` | Same |
| <a name="s109"></a>S109 | `Text.blank` | 5 | `["Text",{},"a\n\nb\n"]` | `"a\n\nb\n"` | Same |
| <a name="s110"></a>S110 | `Text.empty` | 5 | `["Text",{},""]` | `""` | Same |
| <a name="s111"></a>S111 | `Newline.0` | 16 | `["Text",{},"a",["Newline",{"count":0}],"b"]` | `"ab"` | Same |
| <a name="s112"></a>S112 | `Newline.1` | 16 | `["Text",{},"a",["Newline",{"count":1}],"b"]` | `"a\nb"` | Same |
| <a name="s113"></a>S113 | `Newline.2` | 16 | `["Text",{},"a",["Newline",{"count":2}],"b"]` | `"a\n\nb"` | Same |
| <a name="s114"></a>S114 | `Spacer.row` | 7 | `["Box",{},["Text",{},"A"],["Spacer",{}],["Text",{},"B"]]` | `"A     B"` | Same |
| <a name="s115"></a>S115 | `Spacer.column` | 7 | `["Box",{"flexDirection":"column","height":4},["Text",{},"A"],["Spacer",{}],["Text",{},"B"]]` | `"A\n\n\nB"` | Same |
| <a name="s116"></a>S116 | `Box.spacing` | 12 | `["Box",{"padding":2,"paddingX":1,"paddingLeft":3,"borderStyle":"single"},["Text",{},"A"]]` | `"┌──────────┐\n│          │\n│          │\n│   A      │\n│          │\n│          │\n└──────────┘"` | Same |
| <a name="s117"></a>S117 | `Box.wrappedText` | 16 | `["Box",{"width":6},["Text",{},"hello world"]]` | `"hello\nworld"` | Same |
| <a name="s118"></a>S118 | `Text.leadingBlank` | 16 | `["Box",{"flexDirection":"column"},["Text",{},""],["Text",{},"A"]]` | `"A"` | Same |
| <a name="s119"></a>S119 | `Box.percentFraction` | 20 | `["Box",{},["Box",{"width":"42.5%"},["Text",{},"A"]],["Text",{},"B"]]` | `"A       B"` | Same |

## Colors, escapes and transforms

| ID | Input | Columns | Tree | Ink | Dioxus |
| --- | --- | ---: | --- | --- | --- |
| <a name="s120"></a>**S120** | `Text.colorString` | 20 | `["Text",{"color":"red"},"red"]` | `"\u001b[31mred\u001b[39m"` | `"red"` |
| <a name="s121"></a>**S121** | `Box.backgroundString` | 8 | `["Box",{"backgroundColor":"blue"},["Text",{},"a"]]` | `"\u001b[44ma       \u001b[49m"` | `"a"` |
| <a name="s122"></a>**S122** | `Text.ansi` | 20 | `["Text",{},"\u001b[31mred\u001b[0m"]` | `"\u001b[31mred\u001b[39m"` | `"[31mred[0m"` |
| <a name="s123"></a>S123 | `Transform.root` | 20 | `["Transform",{"transform":"uppercase"},"cat"]` | `"CAT"` | Same |
| <a name="s124"></a>**S124** | `Transform.nested` | 20 | `["Text",{},"A",["Transform",{"transform":"uppercase"},"cat"],"Z"]` | `"ACATZ"` | `"AcatZ"` |

## Replay

Run the following from the repository root with Python 3.9+, Node and the Rust toolchain after the [comparison setup](../../README.md#run-the-ink-comparisons) and a Cargo build. It reads the tables above, calls both public string renderers and builds a temporary Rust application offline. Each printed pair is ordered Ink first and Dioxus second. A line marked `changed` differs from this snapshot, including a fixed discrepancy. This diagnostic prints differences without changing the suite or its exit status.

```sh
python3 - <<'PY'
import json, os, re, shutil, subprocess, tempfile, unicodedata
from pathlib import Path

root = Path.cwd()
rows = []
tick = chr(96)
for line in (root / "docs/ink-8/observations.md").read_text().splitlines():
    if line.startswith('| <a name="s'):
        _, label, width, tree, ink, rust = line.removesuffix(' |').split(' | ')
        expected = json.loads(ink.strip(tick))
        actual = expected if rust == "Same" else json.loads(rust.strip(tick))
        rows.append((label.strip(tick), int(width), json.loads(tree.strip(tick)), expected, actual))
assert len(rows) == 124

node = """
import {text} from 'node:stream/consumers'
import {createElement as h} from 'react'
import * as ink from 'ink'
function element(x) {
    if (typeof x === 'string') return x
    const [tag, props, ...children] = x
    if (props.transform === 'uppercase') props.transform = s => s.toUpperCase()
    return h(ink[tag], props, ...children.map(element))
}
for (const [, columns, tree] of JSON.parse(await text(process.stdin)))
    console.log(JSON.stringify(ink.renderToString(element(tree), {columns})))
"""
reference = []
for batch, flag in [(rows[:119], "NO_COLOR"), (rows[119:], "FORCE_COLOR")]:
    env = {k:v for k,v in os.environ.items() if k not in ("NO_COLOR", "FORCE_COLOR")}
    env[flag] = "1"
    output = subprocess.check_output(["node", "--input-type=module", "-e", node],
        input=json.dumps(batch), text=True, cwd=root/"tests/parity", env=env)
    reference.extend(map(json.loads, output.splitlines()))

def literal(v):
    return re.sub(r"\\u(....)", r"\\u{\1}", json.dumps(v, ensure_ascii=False))

def rsx(x):
    if isinstance(x, str):
        return literal(x)
    tag, props, *children = x
    attrs = []
    for key, value in props.items():
        name = re.sub("[A-Z]", lambda m: "_" + m[0].lower(), key)
        if key == "transform":
            attrs.append("transform_line: dioxus_vdom::AttributeValue::any_value(upper as LineTransform),")
        else:
            attrs.append(f"{name}: {literal(value)},")
    return " ".join([("row" if tag == "Box" else tag.lower()), "{", *attrs, *map(rsx, children), "}"])

with tempfile.TemporaryDirectory() as work:
    app = Path(work)
    (app/"src").mkdir()
    shutil.copy(root/"Cargo.lock", app/"Cargo.lock")
    (app/"Cargo.toml").write_text('[package]\nname="ink-samples"\nversion="0.0.0"\nedition="2024"\n'
        '[dependencies]\ndioxus-tui = { path = ' + json.dumps(str(root)) + ' }\n')
    source = ['use dioxus_tui::{LineTransform,prelude::*};',
              'fn upper(s: &str, _: usize) -> String {s.to_uppercase()}', 'fn main() {']
    for _, width, tree, *_ in rows:
        source.append('println!("{:?}",render_to_string(|| rsx! {' + rsx(tree) + '},' + str(width) + '));')
    (app/"src/main.rs").write_text("\n".join(source + ["}"]))
    output = subprocess.check_output(["cargo","run","--quiet","--offline"], cwd=app, text=True)
    actual = [json.loads(re.sub(r"\\u\{([a-f0-9]+)\}", lambda m: json.dumps(chr(int(m[1],16)))[1:-1], s))
              for s in output.splitlines()]

assert len(reference) == len(actual) == len(rows)
count = 0
for (name, _, _, old_ink, old_rust), left, right in zip(rows, reference, actual):
    pair = [unicodedata.normalize("NFC", s) for s in (left, right)]
    count += pair[0] != pair[1]
    if pair[0] != pair[1] or pair != [old_ink, old_rust]:
        print(name, "changed" if pair != [old_ink, old_rust] else "differs", repr(pair))
print(count, "differences in", len(rows), "comparisons")
PY
```
