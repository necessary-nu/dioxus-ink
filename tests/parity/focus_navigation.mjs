import {Fragment, createElement as h} from 'react';
import {useFocus, useFocusManager, useInput} from 'ink';

async function flushTicks() {
    await new Promise(setImmediate);
    await new Promise(setImmediate);
}

async function runSession(observe, controlledClock, targets, drive) {
    return controlledClock(async advance => {
        const trace = [];
        const names = targets.map(target => target.id);
        let now = 0;
        let manager;
        let focused = {};
        let seenKeys = 0;

        function Target({id, isActive, autoFocus}) {
            const handle = useFocus({id, isActive, autoFocus});
            focused[id] = handle.isFocused;
            return null;
        }

        function Scene() {
            manager = useFocusManager();
            focused = {};
            useInput(() => {
                seenKeys += 1;
            });
            return h(
                Fragment,
                null,
                ...targets.map(target =>
                    h(Target, {
                        key: target.id,
                        id: target.id,
                        isActive: target.isActive,
                        autoFocus: target.autoFocus,
                    }),
                ),
            );
        }

        const snap = label => {
            const active = manager.activeId ?? '-';
            const flags = names.map(name => `${name}=${Number(focused[name] ?? false)}`).join(',');
            trace.push(`${label}:${active}[${flags}]#${seenKeys}`);
        };

        await observe(h(Scene), {exitOnCtrlC: false}, async ({stdin}, instance) => {
            await flushTicks();
            await instance.waitUntilRenderFlush();

            const send = async chunk => {
                stdin.write(chunk);
                await flushTicks();
                await instance.waitUntilRenderFlush();
            };
            const sendFlushed = async chunk => {
                stdin.write(chunk);
                await flushTicks();
                now += 20;
                advance(now);
                await flushTicks();
                await instance.waitUntilRenderFlush();
            };
            const call = async fn => {
                fn(manager);
                await flushTicks();
                await instance.waitUntilRenderFlush();
            };

            await drive({snap, send, sendFlushed, call});
        });

        return trace.join('|');
    });
}

async function runDisabledAndWrap(observe, controlledClock) {
    const targets = [
        {id: 'a', isActive: true, autoFocus: false},
        {id: 'b', isActive: false, autoFocus: false},
        {id: 'c', isActive: true, autoFocus: false},
        {id: 'd', isActive: false, autoFocus: false},
        {id: 'e', isActive: true, autoFocus: false},
    ];

    return runSession(observe, controlledClock, targets, async ({snap, send, sendFlushed, call}) => {
        snap('init');
        await call(m => m.focusNext());
        snap('next0');
        await call(m => m.focusPrevious());
        snap('prev-wrap');
        await call(m => m.focusPrevious());
        snap('prev1');
        await call(m => m.focusPrevious());
        snap('prev2');
        await call(m => m.focusNext());
        snap('next1');
        await call(m => m.focusNext());
        snap('next2');
        await call(m => m.focusNext());
        snap('next-wrap');
        await send('\x1b[27u');
        snap('esc-clear');
        await call(m => m.focusPrevious());
        snap('prev0');

        await call(m => m.focus('c'));
        snap('focus-c');
        await call(m => m.focus('missing'));
        snap('focus-missing');
        await call(m => m.focus('b'));
        snap('focus-inactive-b');
        await call(m => m.focus('d'));
        snap('focus-inactive-d');
        await call(m => m.focus('e'));
        snap('focus-e');

        await call(m => m.disableFocus());
        snap('disable');
        await send('\t');
        snap('dis-tab');
        await send('\x1b[Z');
        snap('dis-btab');
        await call(m => m.focusNext());
        snap('dis-next1');
        await call(m => m.focusNext());
        snap('dis-next2');
        await call(m => m.focusPrevious());
        snap('dis-prev1');
        await call(m => m.focusPrevious());
        snap('dis-prev-wrap');
        await call(m => m.focus('missing'));
        snap('dis-focus-miss');
        await call(m => m.focus('b'));
        snap('dis-focus-off');
        await call(m => m.focus('c'));
        snap('dis-focus-c');
        await send('\t');
        snap('dis-tab-active');
        await send('\x1b[Z');
        snap('dis-btab-active');
        await send('\x1b[9u');
        snap('dis-ktab-active');
        await sendFlushed('\x1b');
        snap('dis-esc-legacy');
        await send('\x1b[27u');
        snap('dis-esc-kitty');
        await call(m => m.disableFocus());
        snap('disable-again');
        await call(m => m.focus('a'));
        snap('dis-focus-a');

        await call(m => m.enableFocus());
        snap('enable');
        await send('\t');
        snap('en-tab');
        await send('\x1b[27u');
        snap('en-esc');
    });
}

async function runTabAndEscapeKeys(observe, controlledClock) {
    const targets = [
        {id: 'a', isActive: true, autoFocus: true},
        {id: 'b', isActive: false, autoFocus: false},
        {id: 'c', isActive: true, autoFocus: false},
        {id: 'd', isActive: false, autoFocus: false},
        {id: 'e', isActive: true, autoFocus: false},
    ];

    return runSession(observe, controlledClock, targets, async ({snap, send, sendFlushed, call}) => {
        snap('init');
        for (const [label, seq] of [
            ['tab', '\t'],
            ['btab', '\x1b[Z'],
            ['ktab-press', '\x1b[9u'],
            ['ktab-press1', '\x1b[9;1:1u'],
            ['ktab-repeat', '\x1b[9;1:2u'],
            ['ktab-release', '\x1b[9;1:3u'],
            ['kstab-press', '\x1b[9;2u'],
            ['kstab-repeat', '\x1b[9;2:2u'],
            ['kstab-release', '\x1b[9;2:3u'],
            ['meta-tab', '\x1b\t'],
            ['meta-btab', '\x1b\x1b[Z'],
            ['csi-ctrl-btab', '\x1b[1;5Z'],
            ['csi-alt-btab', '\x1b[1;3Z'],
            ['k-alt-tab', '\x1b[9;3u'],
            ['k-ctrl-tab', '\x1b[9;5u'],
            ['k-ctrl-stab', '\x1b[9;6u'],
            ['k-super-tab', '\x1b[9;9u'],
            ['k-hyper-tab', '\x1b[9;17u'],
            ['k-meta-tab', '\x1b[9;33u'],
            ['k-caps-tab', '\x1b[9;65u'],
            ['k-num-stab', '\x1b[9;130u'],
        ]) {
            await send(seq);
            snap(label);
        }

        await sendFlushed('\x1b\x1b');
        snap('meta-esc');
        for (const [label, seq] of [
            ['k-shift-esc', '\x1b[27;2u'],
            ['k-alt-esc', '\x1b[27;3u'],
            ['k-ctrl-esc', '\x1b[27;5u'],
            ['k-super-esc', '\x1b[27;9u'],
            ['k-hyper-esc', '\x1b[27;17u'],
            ['k-meta-esc', '\x1b[27;33u'],
            ['k-esc-release', '\x1b[27;1:3u'],
        ]) {
            await send(seq);
            snap(label);
        }

        await sendFlushed('\x1b');
        snap('esc-legacy');

        await call(m => m.focus('c'));
        snap('refocus-c');
        await send('\x1b[27;1:1u');
        snap('k-esc-press');

        await call(m => m.focus('e'));
        snap('refocus-e');
        await send('\x1b[27;1:2u');
        snap('k-esc-repeat');

        await call(m => m.focus('a'));
        snap('refocus-a');
        await send('\x1b[27;65u');
        snap('k-caps-esc');

        await call(m => m.focus('c'));
        snap('refocus-c2');
        await send('\x1b[27;129u');
        snap('k-num-esc');
    });
}

async function runEdgeRegistries(observe, controlledClock) {
    const allInactive = await runSession(
        observe,
        controlledClock,
        [
            {id: 'b', isActive: false, autoFocus: false},
            {id: 'd', isActive: false, autoFocus: false},
        ],
        async ({snap, send, call}) => {
            snap('init');
            await call(m => m.focusNext());
            snap('next');
            await call(m => m.focusPrevious());
            snap('prev');
            await call(m => m.focus('b'));
            snap('focus-b');
            await call(m => m.focus('missing'));
            snap('focus-miss');
            await send('\t');
            snap('tab');
            await send('\x1b[Z');
            snap('btab');
            await send('\x1b[27u');
            snap('esc');
        },
    );

    const singleActive = await runSession(
        observe,
        controlledClock,
        [
            {id: 'only', isActive: true, autoFocus: false},
            {id: 'off', isActive: false, autoFocus: false},
        ],
        async ({snap, send, call}) => {
            snap('init');
            await call(m => m.focusPrevious());
            snap('prev');
            await call(m => m.focusNext());
            snap('next');
            await call(m => m.focusPrevious());
            snap('prev2');
            await call(m => m.disableFocus());
            snap('disable');
            await call(m => m.focusNext());
            snap('dis-next');
            await call(m => m.enableFocus());
            snap('enable');
            await send('\x1b[27u');
            snap('esc');
        },
    );

    return `${allInactive}\n${singleActive}`;
}

export async function focusNavigation(observe, controlledClock) {
    return [
        await runDisabledAndWrap(observe, controlledClock),
        await runTabAndEscapeKeys(observe, controlledClock),
        await runEdgeRegistries(observe, controlledClock),
    ].join('\0');
}
