import {PassThrough} from 'node:stream';
import {Fragment, createElement as h, useState} from 'react';
import {Text, render, useApp, useFocus, useFocusManager, useInput, usePaste} from 'ink';

const FLAG_ORDER = [
    'upArrow',
    'downArrow',
    'leftArrow',
    'rightArrow',
    'pageDown',
    'pageUp',
    'home',
    'end',
    'return',
    'escape',
    'tab',
    'backspace',
    'delete',
    'ctrl',
    'shift',
    'meta',
    'super',
    'hyper',
    'capsLock',
    'numLock',
];

const delay = ms => new Promise(resolve => setTimeout(resolve, ms));
const flushTicks = () => new Promise(setImmediate);

function formatKey(input, key) {
    const flags = FLAG_ORDER.filter(name => key[name]);
    const phase = key.eventType ? `@${key.eventType}` : '';
    return `${JSON.stringify(input)}:${flags.join('+')}${phase}`;
}

function createStreams({stdoutTty = true} = {}) {
    const raw = [];
    const pasteModes = [];
    const stdin = Object.assign(new PassThrough(), {
        isTTY: true,
        setRawMode(enabled) {
            raw.push(enabled ? 'on' : 'off');
        },
    });
    const stdout = Object.assign(new PassThrough(), {
        columns: 20,
        rows: 10,
        isTTY: stdoutTty,
    });
    stdout.on('data', chunk => {
        for (const match of String(chunk).matchAll(/\x1b\[\?2004([hl])/g)) {
            pasteModes.push(match[1] === 'h' ? 'on' : 'off');
        }
    });
    return {stdin, stdout, raw, pasteModes};
}

async function runLifecycle() {
    const {stdin, stdout, raw, pasteModes} = createStreams({stdoutTty: true});
    const events = [];
    let setState;
    let app;

    function Child({active, version}) {
        usePaste(
            text => {
                events.push(`child@${version}:${text}`);
            },
            {isActive: active},
        );
        return null;
    }

    function Late() {
        usePaste(text => {
            events.push(`late:${text}`);
        });
        return null;
    }

    function App() {
        app = useApp();
        const [st, update] = useState({
            parentDefault: false,
            parentActive: false,
            childActive: false,
            inputActive: false,
            showLate: false,
            ver: 1,
        });
        setState = update;
        const parentHandler = text => {
            events.push(`parent@${st.ver}:${text}`);
        };
        if (st.parentDefault) {
            usePaste(parentHandler);
        } else {
            usePaste(parentHandler, {isActive: st.parentActive});
        }
        useInput(
            input => {
                events.push(`in:${JSON.stringify(input)}`);
            },
            {isActive: st.inputActive},
        );
        return h(
            Fragment,
            null,
            h(Child, {active: st.childActive, version: st.ver}),
            st.showLate ? h(Late) : null,
            h(Text, null, 'ok'),
        );
    }

    const trace = [];
    const instance = render(h(App), {
        stdin,
        stdout,
        interactive: true,
        patchConsole: false,
        kittyKeyboard: {mode: 'disabled'},
    });
    const record = label => {
        trace.push(`${label}:${events.splice(0).join(',')}[${raw.join(',')}][${pasteModes.join(',')}]`);
    };
    const apply = async patch => {
        setState(prev => ({...prev, ...patch}));
        await delay(10);
    };
    const sendPaste = async (label, payload) => {
        events.length = 0;
        stdin.write(`\x1b[200~${payload}\x1b[201~`);
        await delay(10);
        record(label);
    };

    try {
        await delay(10);
        record('mount');

        await apply({parentDefault: true});
        await sendPaste('first-on', 'one');

        await apply({childActive: true});
        await sendPaste('second-on', 'two');

        await apply({ver: 2});
        await sendPaste('replace', 'three');

        await apply({childActive: false, inputActive: true});
        await sendPaste('child-off', 'four');

        await apply({parentDefault: false, parentActive: false});
        await sendPaste('last-off', 'five');

        await apply({childActive: true});
        await sendPaste('reactivate', 'six');

        await app.suspendTerminal(async () => {
            record('suspended');
        });
        await delay(10);
        await sendPaste('resumed', 'seven');

        await apply({childActive: false, inputActive: false});
        record('all-off');

        await apply({showLate: true});
        await sendPaste('late-on', 'eight');

        await apply({showLate: false});
        record('late-off');

        await apply({showLate: true});
        record('pre-unmount');
    } finally {
        instance.unmount();
    }
    await instance.waitUntilExit();
    record('end');
    return trace.join('|');
}

async function runMatrix() {
    const entries = [];
    for (const [label, stdoutTty, interactive] of [
        ['tty-on', true, true],
        ['tty-off', true, false],
        ['pipe-on', false, true],
        ['pipe-off', false, false],
    ]) {
        const {stdin, stdout, raw, pasteModes} = createStreams({stdoutTty});
        let app;
        function App() {
            app = useApp();
            usePaste(() => {});
            return h(Text, null, 'ok');
        }
        const instance = render(h(App), {
            stdin,
            stdout,
            interactive,
            patchConsole: false,
            kittyKeyboard: {mode: 'disabled'},
        });
        const snap = () => `[${raw.join(',')}][${pasteModes.join(',')}]`;
        let before;
        let during;
        let after;
        try {
            await delay(10);
            before = snap();
            await app.suspendTerminal(async () => {
                during = snap();
            });
            await delay(10);
            after = snap();
        } finally {
            instance.unmount();
        }
        await instance.waitUntilExit();
        entries.push(`${label}:b=${before},s=${during},r=${after},e=${snap()}`);
    }
    return entries.join('|');
}

async function runFragments(observe, controlledClock) {
    const parts = [];

    {
        const trace = [];
        function App() {
            useInput((input, key) => trace.push(`in:${formatKey(input, key)}`));
            usePaste(text => trace.push(`paste:${JSON.stringify(text)}`));
            return null;
        }
        await observe(h(App), {exitOnCtrlC: true}, async ({stdin}) => {
            const send = async chunk => {
                stdin.write(chunk);
                await flushTicks();
            };

            const payload = 'line1\r\n\t\x03\x1b[A\x1b[?1u\x1b[200~nested\x1b[201x\x7f\x08\x1b';
            for (const ch of `\x1b[200~${payload}\x1b[201~`) {
                await send(ch);
            }

            for (const piece of ['\x1b[200', '~', 'é', '界', '\x1b[201', '~']) {
                await send(piece);
            }

            const start = '\x1b[200~';
            const end = '\x1b[201~';
            for (let cut = 1; cut < start.length; cut++) {
                await send(start.slice(0, cut));
                await send(start.slice(cut) + 'p\x03q' + end.slice(0, cut));
                await send(end.slice(cut));
            }

            await send('pre\x1b[200~mid\x03\x1b[201~post');
            await send('\x1b[200~first\x1b[201~\x1b[200~second\x1b[201~');
            await send('\x1b[200~\x1b[201~');
        });
        parts.push(trace.join('|'));
    }

    parts.push(
        await controlledClock(async advance => {
            const trace = [];
            function App() {
                useInput((input, key) => trace.push(`in:${formatKey(input, key)}`));
                usePaste(text => trace.push(`paste:${JSON.stringify(text)}`));
                return null;
            }
            await observe(h(App), {exitOnCtrlC: true}, async ({stdin}) => {
                const send = async chunk => {
                    stdin.write(chunk);
                    await flushTicks();
                };
                await send('\x1b[200');
                advance(50);
                await flushTicks();
                trace.push('@50');
                await send('~ok\x1b[201~');

                await send('\x1b[200~part1');
                advance(100);
                await flushTicks();
                trace.push('@100');
                await send('\x1b[201');
                advance(150);
                await flushTicks();
                trace.push('@150');
                await send('~');
            });
            return trace.join('|');
        }),
    );

    {
        const trace = [];
        let setPasteActive;
        function App() {
            const [active, set] = useState(true);
            setPasteActive = set;
            useInput((input, key) => trace.push(`in:${formatKey(input, key)}`));
            usePaste(text => trace.push(`paste:${JSON.stringify(text)}`), {isActive: active});
            return null;
        }
        await observe(h(App), {exitOnCtrlC: true}, async ({stdin}) => {
            stdin.write('\x1b[200~half');
            await delay(30);
            setPasteActive(false);
            await delay(10);
            stdin.write('-done\x1b[201~');
            await delay(10);
        });
        parts.push(trace.join('|'));
    }

    {
        const trace = [];
        let setActive;
        function App() {
            const [active, set] = useState(true);
            setActive = set;
            usePaste(text => trace.push(`paste:${JSON.stringify(text)}`), {isActive: active});
            return null;
        }
        await observe(h(App), {}, async ({stdin}) => {
            stdin.write('\x1b[200~stale');
            await delay(10);
            setActive(false);
            await delay(10);
            setActive(true);
            await delay(10);
            stdin.write('\x1b[200~fresh\x1b[201~');
            await delay(10);
        });
        parts.push(trace.join('|'));
    }

    return parts.join('\n');
}

async function runFallback(observe) {
    const sections = [];

    {
        const trace = [];
        let currentFocus = '-';
        function App() {
            useFocus({id: 'f1', autoFocus: true});
            useFocus({id: 'f2'});
            const manager = useFocusManager();
            currentFocus = manager.activeId ?? '-';
            usePaste(() => trace.push('unexpected-paste'), {isActive: false});
            useInput((input, key) => {
                trace.push(`in(${formatKey(input, key)})`);
            });
            return null;
        }
        await observe(h(App), {exitOnCtrlC: false}, async ({stdin}) => {
            trace.push(`focus=${currentFocus}`);
            for (const payload of [
                'hello\nworld',
                '',
                '\x03',
                'a\x03b',
                '\x1b[A',
                '\t',
                '\x1b',
                '\r',
                'A',
                '\x1b[97;5:2u',
                '\x1b[?0u',
            ]) {
                stdin.write(`\x1b[200~${payload}\x1b[201~`);
                await delay(10);
                trace.push(`focus=${currentFocus}`);
            }
        });
        sections.push(trace.join('|'));
    }

    for (const payload of ['\x03', 'a\x03b']) {
        const trace = [];
        function App() {
            useInput((input, key) => trace.push(formatKey(input, key)));
            return null;
        }
        await observe(h(App), {exitOnCtrlC: true}, async ({stdin}) => {
            stdin.write(`\x1b[200~${payload}\x1b[201~`);
            await delay(10);
            stdin.write('after');
            await delay(10);
        });
        sections.push(trace.join('|'));
    }

    return sections.join('\n');
}

export async function paste(observe, controlledClock) {
    return [
        await runLifecycle(),
        await runMatrix(),
        await runFragments(observe, controlledClock),
        await runFallback(observe),
    ].join('\n') + '\n';
}
