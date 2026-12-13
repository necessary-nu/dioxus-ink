import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { PassThrough, Writable } from 'node:stream';
import { setTimeout as delay } from 'node:timers/promises';
import { createElement as h, useState, useRef, useLayoutEffect, Suspense } from 'react';
import * as ink from 'ink';
import xterm from '@xterm/headless';
import { readerStates } from './states.mjs';
import { roles } from './roles.mjs';
import { readerLive } from './reader_live.mjs';
import { raw } from './raw.mjs';
import { labels } from './labels.mjs';
import { staticItems } from './static_items.mjs';
import { escapes } from './escapes.mjs';
import { depth, palette } from './colors.mjs';
import { writers } from './writers.mjs';
import { width } from './width.mjs';
import { geometry } from './geometry.mjs';
import { scheduler } from './scheduler.mjs';

const {
    Box,
    Text,
    Newline,
    Spacer,
    Static,
    Transform,
    renderToString,
    render,
    useInput,
    usePaste,
    useFocus,
    useFocusManager,
    useApp,
    useStdin,
    useWindowSize,
    useCursor,
    useIsScreenReaderEnabled,
    measureElement,
    useBoxMetrics,
    useAnimation,
    useStdout,
    useStderr,
    kittyFlags,
    kittyModifiers,
} = ink;
const binary = process.argv[2];
const text = (value, props) => h(Text, props, value);
const box = (props, ...children) => h(Box, props, ...children);
const column = (...children) => box({ flexDirection: 'column' }, ...children);
const rust = (name) => execFileSync(binary, [name], { encoding: 'utf8', timeout: 8000 });
const string = (element, columns) => renderToString(element, { columns });
const renderCases = {
    children: () => {
        const between = (child) => box({ gap: 2 }, text('L'), child, text('R'));
        const cases = [
            between(h(Text)),
            between(text('')),
            between(''),
            between(h(Text, null, 0, text(42))),
            box({}, 'raw'),
            ' ',
            h(Text, null, 'x', text(box({}, text('bad')))),
        ];
        return cases.map((element) => {
            try {
                return string(element, 80);
            } catch (error) {
                return error.message;
            }
        }).join('\0');
    },
    components: () =>
        string(
            column(
                box({}, h(Text, null, 'a', text('b')), h(Spacer), text('end')),
                h(
                    Transform,
                    { transform: (s, i) => i + '-' + s },
                    'line',
                    h(Newline, { count: 2 }),
                    'end'
                )
            ),
            16
        ),
    flex: () =>
        string(
            box(
                { paddingX: 1, gap: 1, height: 3, alignItems: 'center' },
                box({ width: '50%', justifyContent: 'center' }, text('a')),
                box({ marginLeft: 1, flexGrow: 1, justifyContent: 'flex-end' }, text('b'))
            ),
            16
        ),
    position: () =>
        string(
            box(
                { flexDirection: 'row-reverse', flexWrap: 'wrap', gap: 1 },
                ...['one', 'two', 'three'].map((s) => box({ width: 7 }, text(s))),
                box({ display: 'none' }, text('hidden')),
                box({ position: 'absolute', left: 0, top: 1 }, text('+'))
            ),
            16
        ),
    scroll: () =>
        string(
            box(
                { width: 6, height: 1, overflow: 'hidden', contentOffsetX: 2, contentOffsetY: 1 },
                box({ flexShrink: 0, width: 8, flexDirection: 'column' }, text('top\nA界bcdef'))
            ),
            8
        ),
    escapes,
    wrap: () =>
        string(
            column(
                h(Text, null, '界 e', text('\u0301'), ' test'),
                text('a bcdefgh\nsecond', { wrap: 'hard' })
            ),
            6
        ),
    truncate: () =>
        string(
            column(
                ...['truncate-start', 'truncate-middle', 'truncate-end', 'truncate'].map((wrap) =>
                    text('abcdefgh\n1234567', { wrap })
                )
            ),
            6
        ),
    borders: () =>
        string(
            column(
                ...[
                    'single',
                    'round',
                    'double',
                    'bold',
                    'singleDouble',
                    'doubleSingle',
                    'classic',
                    'arrow',
                ].map((borderStyle) =>
                    box({ borderStyle, borderColor: 'red', borderBottom: false }, text('x'))
                )
            ),
            6
        ),
    spans: () =>
        string(
            h(
                Text,
                { color: 'red', bold: true },
                'R',
                text('B', { color: 'blue', underline: true, backgroundColor: 'yellow' }),
                text('I', { italic: true, strikethrough: true, dimColor: true, inverse: true })
            ),
            6
        ),
};

async function borderColors() {
    const frame = (stage) => box({
        borderStyle: 'single',
        width: 5,
        height: 3,
        borderColor: 'cyan',
        borderBackgroundColor: 'magenta',
        borderDimColor: stage !== 2,
        ...(stage > 0 && stage < 4 ? {
            borderTopColor: 'red',
            borderRightColor: 'yellow',
            borderBottomColor: 'green',
            borderLeftColor: 'blue',
            borderTopBackgroundColor: 'blue',
            borderRightBackgroundColor: 'red',
            borderBottomBackgroundColor: 'yellow',
            borderLeftBackgroundColor: 'green',
            borderTopDimColor: stage === 2,
            borderRightDimColor: stage >= 2,
            borderBottomDimColor: stage >= 2,
            borderLeftDimColor: stage === 2,
        } : {}),
    }, text('x'));
    const snapshots = [];
    await observe(frame(0), { debug: true }, async (state, instance) => {
        await instance.waitUntilRenderFlush();
        snapshots.push(state.out);
        for (let stage = 1; stage <= 4; stage++) {
            state.out = '';
            instance.rerender(frame(stage));
            await instance.waitUntilRenderFlush();
            snapshots.push(state.out);
        }
    });
    return snapshots.join('\n');
}

async function observe(element, options = {}, drive = async () => {}) {
    const stdin = Object.assign(new PassThrough(), {
        isTTY: true,
        setRawMode(on) {
            this.isRaw = on;
        },
    });
    const stdout = Object.assign(new PassThrough(), { columns: 20, rows: 24, isTTY: true });
    const stderr = new PassThrough();
    const result = { stdin, stdout, stderr, out: '', err: '' };
    stdout.on('data', (data) => {
        result.out += data;
        stdout.bytesWritten = Buffer.byteLength(result.out);
    });
    stderr.on('data', (data) => (result.err += data));
    const instance = render(element, {
        stdin,
        stdout,
        stderr,
        interactive: false,
        patchConsole: false,
        kittyKeyboard: { mode: 'disabled' },
        ...options,
    });
    try {
        await delay(10);
        await drive(result, instance);
        await instance.waitUntilRenderFlush();
    } finally {
        instance.unmount();
    }
    result.exit = await instance.waitUntilExit();
    return result;
}

async function windowSize() {
    const stdout = new PassThrough();
    let latest;
    function Dimensions() {
        const { columns, rows } = useWindowSize();
        const value = columns + 'x' + rows;
        useLayoutEffect(() => {
            latest = value;
        });
        return text(value);
    }
    const sizes = [];
    await observe(h(Dimensions), { stdout }, async (_, app) => {
        sizes.push(latest);
        for (const [columns, rows] of [[61, 13], [0, 12], [23, undefined], [0, 0], [44, 23], [44, 24]]) {
            Object.assign(stdout, { columns, rows });
            stdout.emit('resize');
            await delay(0);
            await app.waitUntilRenderFlush();
            sizes.push(latest);
        }
    });
    return sizes.join('|');
}

async function metrics() {
    let element;
    function Measured() {
        const ref = useRef(null);
        const b = useBoxMetrics(ref);
        useLayoutEffect(() => {
            element = measureElement(ref.current);
        });
        return column(
            box(
                { ref, marginLeft: 1, borderStyle: 'single', width: '50%', paddingX: 1 },
                text('box')
            ),
            text([b.width, b.height, b.clientWidth, b.clientHeight].join(' '))
        );
    }
    const result = await observe(h(Measured));
    const { x, y, width, height, clientWidth, clientHeight } = element;
    return (
        [x, y, width, height, clientWidth, clientHeight].join(' ') + '\n' + result.out.slice(0, -1)
    );
}

async function refs() {
    const seen = new Map();
    const lines = [];
    let readings;
    function Panel({ stage }) {
        const primary = useRef(null);
        const sibling = useRef(null);
        const a = useBoxMetrics(primary);
        const b = useBoxMetrics(sibling);
        useLayoutEffect(() => {
            readings = [[primary, a], [sibling, b]];
        });
        const order = ['ab', 'ba', 'bc', 'b', 'bc', 'bc', 'bc'][stage];
        return box(
            { marginLeft: 1, marginTop: 1, paddingLeft: 2, paddingTop: 1 },
            ...[...order].map(key => box({
                key,
                id: 'duplicate',
                borderStyle: 'single',
                height: 3,
                width: { a: 4, b: 6, c: 5 }[key],
                ref: key === 'b' ? sibling : stage === 5 ? null : primary,
            }))
        );
    }
    await observe(h(Panel, { stage: 0 }), {}, async (_, app) => {
        for (let stage = 0; stage <= 6; stage++) {
            if (stage > 0) app.rerender(h(Panel, { stage }));
            await app.waitUntilRenderFlush();
            for (const [{ current }, local] of readings) {
                if (!current) {
                    if (local.hasMeasured) throw Error('Detached box still has metrics');
                    lines.push('-');
                    continue;
                }
                if (!local.hasMeasured) throw Error('Mounted box has no metrics');
                if (!seen.has(current)) seen.set(current, seen.size);
                const m = measureElement(current);
                lines.push([
                    seen.get(current), m.x, m.y, m.width, m.height, m.clientWidth, m.clientHeight,
                    local.left, local.top, local.width, local.height, local.clientWidth, local.clientHeight,
                ].join(' '));
            }
        }
    });
    return lines.join('\n') + '\n';
}

async function insets() {
    async function snapshot(step, fresh) {
        const panel = { current: null };
        const marker = { current: null };
        const view = (i) => box(
            { borderStyle: 'single', height: 7 },
            box(
                {
                    key: 'panel', ref: panel, marginLeft: 3, marginTop: 1,
                    ...(i < 2 ? { position: ['static', 'relative'][i], width: 5, height: 3 } : {}),
                    ...(i < 3 ? { top: 1, left: 1 } : {}),
                },
                text('O'), box({ ref: marker, position: 'absolute', top: 1, left: 1 }, text('+'))
            )
        );
        let sizes;
        const start = fresh ? step : 0;
        const result = await observe(view(start), {}, async (_, instance) => {
            for (let i = start + 1; i <= step; i++) {
                instance.rerender(view(i));
                await instance.waitUntilRenderFlush();
            }
            sizes = [panel, marker].map(ref => {
                const m = measureElement(ref.current);
                return [m.x, m.y, m.width, m.height].join(' ');
            });
        });
        return sizes.join('\n') + '\n' + result.out;
    }
    let result = '';
    for (let step = 0; step < 4; step++) {
        const updated = await snapshot(step, false);
        if (updated !== await snapshot(step, true)) throw Error('Ink style removal at step ' + step);
        result += updated;
    }
    return result;
}

async function custom() {
    const borderStyle = {
        topLeft: 'AA', top: 'ab', topRight: 'TT', right: 'rt',
        bottomRight: 'RB', bottom: '=-', bottomLeft: 'BL', left: 'lt',
    };
    const sizes = [];
    function Panel({ index, width, ...options }) {
        const ref = useRef(null);
        useLayoutEffect(() => {
            const m = measureElement(ref.current);
            sizes[index] = [m.width, m.height, m.clientWidth, m.clientHeight].join(' ');
        });
        return box({ ref, borderStyle, width, height: 4, ...options }, text('x'));
    }
    const result = await observe(column(
        h(Panel, { index: 0, width: 5 }),
        h(Panel, { index: 1, width: 5, borderLeft: false, borderBottom: false }),
        h(Panel, { index: 2, width: 2 }),
        h(Panel, { index: 3, width: 4, borderRight: false, borderTop: false })
    ));
    return sizes.join('\n') + '\n' + result.out;
}

async function kitty() {
    const requests = [
        undefined,
        [],
        ['disambiguateEscapeCodes'],
        ['reportEventTypes'],
        ['reportAlternateKeys'],
        ['reportAllKeysAsEscapeCodes'],
        ['reportAssociatedText'],
        ['disambiguateEscapeCodes', 'reportEventTypes', 'reportAllKeysAsEscapeCodes'],
        Object.keys(kittyFlags),
    ];
    const controls = (bytes) => {
        const sequences = bytes.match(/\x1b\[[<>]\d*u/g);
        if (sequences?.length !== 2 || !/^\x1b\[>\d+u$/.test(sequences[0]) || sequences[1] !== '\x1b[<u')
            throw Error('missing or repeated Kitty push/pop');
        return sequences;
    };
    const pushes = [];
    for (const flags of requests) pushes.push(controls(await jobs('kitty', flags)));
    let fields = '';
    for (const parameter of [1, 2, 3, 5, 9, 17, 33, 65, 129, 256]) {
        const bits = Object.values(kittyModifiers).map((bit) => Number(Boolean((parameter - 1) & bit)));
        fields += parameter + '=' + bits.join('') + '\n';
    }
    const observed = rust('kitty').split('\0');
    const modifiers = observed.pop();
    emit('kitty', [pushes, fields], [observed.map(controls), modifiers]);
}

async function keys() {
    let log = '';
    function Keys() {
        useInput(() => (log += 'inactive'), { isActive: false });
        useInput((s, key) => {
            const kind = key.eventType ?? 'press';
            log +=
                s +
                ' ' +
                kind[0].toUpperCase() +
                kind.slice(1) +
                ' ' +
                key.ctrl +
                ' ' +
                key.shift +
                '|';
        });
        usePaste((s) => (log += 'paste ' + s + '|'));
        return null;
    }
    await observe(h(Keys), { exitOnCtrlC: false }, async ({ stdin }) => {
        for (const seq of [
            'A',
            '\x03',
            '\x1b[97;' + (1 + kittyModifiers.ctrl) + ':2u',
            '\x1b[97;1:3u',
            '\x1b[200~xy\nz\x1b[201~',
        ]) {
            stdin.write(seq);
            await delay(10);
        }
    });
    return log;
}

async function incremental() {
    function Revisions({ step }) {
        useCursor().setCursorPosition({ x: step === 0 ? 0 : 3, y: 0 });
        return column(
            text('steady'),
            text('界 😀 ' + (step < 3 ? 'long' : 'x'), { color: step < 4 ? 'green' : 'blue' }),
            text('next ' + (step < 5 ? 'a' : 'a\u0301')),
            step < 6 || step === 7 ? text('tail') : null
        );
    }
    const options = { interactive: true, incrementalRendering: true, maxFps: 1000 };
    const result = await observe(h(Revisions, { step: 0 }), options, async (state, instance) => {
        await instance.waitUntilRenderFlush();
        for (let step = 1; step <= 7; step++) {
            state.out += '\0';
            instance.rerender(h(Revisions, { step }));
            await instance.waitUntilRenderFlush();
        }
        state.out += '\0';
    });
    return result.out;
}

async function changes(bytes) {
    const chunks = bytes.split('\0');
    const writes = chunks.map((chunk) => ({
        silent: chunk.length === 0,
        text: chunk.replace(/\x1b\[[?\d;]*[a-zA-Z]|[\r\n]/g, '').normalize('NFC'),
    }));
    return [writes, await terminal(chunks)];
}

async function focus() {
    let trace = '',
        current;
    function Last() {
        useFocus({ id: 'c' });
        return null;
    }
    function Fields() {
        const [visible, show] = useState(true);
        const manager = useFocusManager();
        current = manager.activeId ?? '-';
        useFocus({ id: 'a', autoFocus: true });
        useFocus({ id: 'b', isActive: false });
        useInput((s) => {
            if (s === 'd') manager.disableFocus();
            if (s === 'e') manager.enableFocus();
            if (s === 'a') manager.focus('a');
            if (s === 'x') show(false);
        });
        return visible ? h(Last) : null;
    }
    await observe(h(Fields), {}, async ({ stdin }) => {
        trace += current;
        for (const key of ['\t', '\x1b[Z', 'd', '\t', 'e', '\x1b[Z', '\t', 'x', 'a']) {
            stdin.write(key);
            await delay(10);
            trace += current;
        }
    });
    return trace;
}

function Accessible() {
    const reader = useIsScreenReaderEnabled();
    return box(
        { 'aria-role': 'checkbox', 'aria-state': { checked: true } },
        text('✓', { 'aria-label': 'accept' }),
        text('extra', { 'aria-hidden': reader })
    );
}

async function readerModes() {
    function Mode() {
        const flag = String(useIsScreenReaderEnabled());
        return text('visual ' + flag, { 'aria-label': 'spoken ' + flag });
    }
    const original = process.env.INK_SCREEN_READER;
    const reference = [];
    const actual = [];
    try {
        for (const setting of [undefined, 'true', 'false', 'TRUE', '1']) {
            if (setting === undefined) delete process.env.INK_SCREEN_READER;
            else process.env.INK_SCREEN_READER = setting;
            let output = '';
            for (const options of [{}, { isScreenReaderEnabled: true }, { isScreenReaderEnabled: false }]) {
                output += (await observe(h(Mode), options)).out;
            }
            reference.push(output + string(h(Mode), 20));
            actual.push(rust('reader-mode'));
        }
    } finally {
        if (original === undefined) delete process.env.INK_SCREEN_READER;
        else process.env.INK_SCREEN_READER = original;
    }
    emit('reader-mode', reference, actual);
}

async function jobs(name, flags) {
    let app;
    function Jobs({ count, revision = count }) {
        app = useApp();
        const { setCursorPosition } = useCursor();
        setCursorPosition({ x: 2, y: 0 });
        return column(
            h(Static, { items: Array.from({ length: count }, (_, i) => i) }, (i) =>
                text('job' + i, { key: i })
            ),
            text('count=' + revision)
        );
    }
    const options = {
        interactive: ['inline', 'alternate', 'kitty'].includes(name),
        alternateScreen: name === 'alternate',
        debug: name === 'debug',
        incrementalRendering: true,
        maxFps: 1000,
    };
    if (name === 'kitty') options.kittyKeyboard = { mode: 'enabled', flags };
    const checkpoint = (state) => {
        if (['inline', 'alternate'].includes(name)) state.out += '\0';
    };
    const result = await observe(h(Jobs, { count: 1 }), options, async (streams, instance) => {
        await instance.waitUntilRenderFlush();
        checkpoint(streams);
        if (name === 'inline') {
            instance.clear();
            checkpoint(streams);
            instance.rerender(h(Jobs, { count: 1 }));
            await instance.waitUntilRenderFlush();
        }
        if (name === 'alternate') await app.suspendTerminal(async () => checkpoint(streams));
        checkpoint(streams);
        if (name === 'inline') {
            instance.rerender(h(Jobs, { count: 1, revision: 0 }));
            await instance.waitUntilRenderFlush();
            checkpoint(streams);
        }
        instance.rerender(h(Jobs, { count: 2 }));
        await instance.waitUntilRenderFlush();
        checkpoint(streams);
    });
    return result.out;
}

async function controlledClock(run) {
    let now = 0;
    const date = Date.now;
    Date.now = () => now;
    const original = globalThis.setTimeout;
    const cancel = globalThis.clearTimeout;
    const time = performance.now;
    const timers = new Set();
    performance.now = () => now;
    globalThis.setTimeout = (fn, ms = 0, ...args) => {
        const timer = { due: now + ms, run: () => fn(...args) };
        timers.add(timer);
        return timer;
    };
    globalThis.clearTimeout = (timer) => {
        if (!timers.delete(timer)) cancel(timer);
    };
    try {
        const advance = (time) => {
            now = time;
            for (const timer of [...timers]) {
                if (timer.due <= now && timers.delete(timer)) timer.run();
            }
        };
        return await run(advance, () => [...timers].map(timer => timer.due));
    } finally {
        Date.now = date;
        performance.now = time;
        globalThis.setTimeout = original;
        globalThis.clearTimeout = cancel;
    }
}

async function clock() {
    let state, log = '';
    function Clock(options) {
        state = useAnimation(options);
        return text(String(state.frame));
    }
    async function replay(advance, steps, debug) {
        let options = { interval: 50 };
        await observe(h(Clock, options), { debug, maxFps: 20 }, async (_, app) => {
            for (const step of steps.trim().split(/\s+/)) {
                if (step === 'reset') {
                    state.reset();
                } else if (step.startsWith('ms=')) {
                    const interval = step === 'ms=default' ? undefined : Number(step.slice(3));
                    options = { ...options, interval };
                    app.rerender(h(Clock, options));
                } else if (step === 'pause' || step === 'resume') {
                    options = { ...options, isActive: step === 'resume' };
                    app.rerender(h(Clock, options));
                } else {
                    advance(Number(step));
                }
                await new Promise(setImmediate);
                await app.waitUntilRenderFlush();
                log += step + ' ' + [state.frame, state.time, state.delta].join(':') + '\n';
            }
        });
    }
    const [paced, unthrottled] = readFileSync('clock.txt', 'utf8').split(/\r?\n\r?\n/);
    await controlledClock((advance) => replay(advance, paced, false));
    await controlledClock((advance) => replay(advance, unthrottled, true));
    return log;
}

async function hostModes(command) {
    const cases = JSON.parse(execFileSync('python3', ['-B', 'host_mode.py', ...command], {
        encoding: 'utf8',
        timeout: 30000,
    }));
    for (const [name, bytes] of Object.entries(cases)) {
        const modes = Array.from(bytes.matchAll(/\x1b\[\?25([lh])/g), (match) => match[1]);
        const transitions = modes.filter((mode, i) => modes[i - 1] !== mode);
        cases[name] = [transitions, await terminal([bytes], 40)];
    }
    return cases;
}

async function initialStreams() {
    function Session({ name }) {
        const { write } = useStderr();
        const [keys, setKeys] = useState('');
        useLayoutEffect(() => {
            write(name + ' started\n');
        }, []);
        useInput((key) => setKeys((previous) => previous + key));
        return text(name + ' ' + keys);
    }
    let startup, right;
    const left = await observe(h(Session, { name: 'left' }), {}, async (a) => {
        right = await observe(h(Session, { name: 'right' }), {}, async (b) => {
            startup = [a.err, b.err];
            for (const [first, second] of [['a', 'x'], ['é', '界']]) {
                a.stdin.write(first);
                b.stdin.write(second);
                await delay(10);
            }
        });
    });
    return [...startup, left.out, right.out].join('\0');
}

async function streams() {
    let log, error;
    function Logging() {
        log = useStdout().write;
        error = useStderr().write;
        return text('live');
    }
    const result = await observe(h(Logging), { patchConsole: true }, async () => {
        log('notice\n');
        error('warning\n');
    });
    return result.err + result.out;
}

async function renderMetrics(advance, [kind, ...steps], delayed) {
    let events = '', bytes = '', acknowledge;
    const record = (event) => {
        events += Date.now() + event + ' ';
    };
    const stdout = Object.assign(new Writable({
        write(chunk, _, done) {
            bytes += chunk;
            if (!chunk.includes('!')) return done();
            record('W');
            const finish = () => {
                record('A');
                done();
            };
            if (delayed) acknowledge = finish;
            else finish();
        },
    }), { isTTY: true, columns: 20, rows: 24 });
    const stdin = Object.assign(new PassThrough(), { isTTY: true, setRawMode() {} });
    function Panel() {
        const [count, set] = useState(0);
        useInput(() => set((n) => n + 1));
        const { frame } = useAnimation({ interval: 1, isActive: kind === 'timer' });
        return box({}, text('v' + count + '/' + frame), h(Spacer), text('!'));
    }
    const app = render(h(Panel), {
        stdin, stdout, interactive: true, patchConsole: false,
        ...(delayed ? { maxFps: 20 } : {}),
        onRender({ renderTime }) {
            if (!Number.isFinite(renderTime) || renderTime < 0) throw Error('invalid render time');
            record('C');
        },
    });
    try {
        for (const step of ['0', ...steps]) {
            advance(parseInt(step, 10));
            if (step.endsWith('k')) stdin.write('x');
            if (step.endsWith('+')) {
                stdout.columns++;
                stdout.emit('resize');
            }
            // Timer-driven state changes schedule a React commit on the next turn.
            await new Promise(setImmediate);
            await new Promise(setImmediate);
            acknowledge?.();
            acknowledge = undefined;
        }
        return { events, bytes, columns: stdout.columns };
    } finally {
        app.unmount();
        await app.waitUntilExit();
    }
}

async function compareFrames() {
    const scenarios = readFileSync('frames.txt', 'utf8').trim().split(/\r?\n/);
    const traces = rust('render').split('\0');
    const inkFrames = [], rustFrames = [];
    for (const delayed of [false, true]) {
        for (const line of scenarios) {
            const steps = line.split(' ');
            const { events, bytes, columns } = await controlledClock((advance) =>
                renderMetrics(advance, steps, delayed)
            );
            const cells = async (data) => (await terminal([data], columns))[0].lines;
            inkFrames.push([events, await cells(bytes)]);
            rustFrames.push([traces.shift(), await cells(traces.shift())]);
        }
    }
    if (traces.length !== 1 || traces[0] !== '') throw Error('unexpected frame capture');
    emit('render', inkFrames, rustFrames);
}

async function exits() {
    let trace = '';
    for (const result of [7, new Error('cancelled')]) {
        let finish;
        function Exit() {
            finish = useApp().exit;
            return text('live');
        }
        let streams;
        let outcome;
        try {
            const finished = await observe(h(Exit), { interactive: true }, async (state) => {
                streams = state;
                finish(result);
            });
            outcome = finished.exit;
        } catch (error) {
            outcome = error.message;
        }
        trace += outcome + ' ' + streams.out.includes('\x1b[?25h') + '\n';
    }
    return trace;
}

async function suspense() {
    let ready = false;
    const { promise, resolve } = Promise.withResolvers();
    function Delayed() {
        if (!ready) throw promise;
        return text('resolved');
    }
    const view = h(Suspense, { fallback: text('pending') }, h(Delayed));
    const observations = [];
    await observe(view, { concurrent: true, interactive: true }, async (state, instance) => {
        await instance.waitUntilRenderFlush();
        if (state.out.includes('pending')) observations.push('pending');
        ready = true;
        resolve();
        for (let i = 0; i < 100 && !state.out.includes('resolved'); i++) await delay(10);
        if (state.out.includes('resolved')) observations.push('resolved');
    });
    return observations.join('\n') + '\n';
}

function Interactive() {
    const { columns, rows } = useWindowSize();
    const [label, setLabel] = useState('ready');
    const { exit } = useApp();
    const { isRawModeSupported } = useStdin();
    useInput((s, key) => {
        if (key.return) setLabel('enter');
        if (s === 'a' && key.ctrl) setLabel(key.eventType);
        if (s === 'q') exit();
    });
    usePaste(setLabel);
    return text((isRawModeSupported ? label : 'no raw') + '-' + columns + 'x' + rows);
}

async function terminal(chunks, cols = 20) {
    const term = new xterm.Terminal({
        cols,
        rows: cols === 40 ? 10 : 24,
        allowProposedApi: true,
        convertEol: true,
    });
    const states = [];
    let visible = true;
    for (const [i, chunk] of chunks.entries()) {
        if (cols === 40 && i === chunks.length - 2) term.resize(32, 10);
        await new Promise((resolve) => term.write(chunk, resolve));
        for (const match of chunk.matchAll(/\x1b\[\?25([lh])/g)) visible = match[1] === 'h';
        const screen = term.buffer.active;
        const lines = [];
        for (let y = 0; y < screen.length; y++) {
            const line = screen.getLine(y);
            const cells = [];
            for (let x = 0; x < term.cols; x++) {
                const c = line.getCell(x);
                const flags = [
                    c.isBold(),
                    c.isDim(),
                    c.isItalic(),
                    c.isUnderline(),
                    c.isInverse(),
                    c.isStrikethrough(),
                ].map(Number);
                if ((c.getChars() && c.getChars() !== ' ') || !c.isBgDefault()) {
                    cells.push([x, c.getChars(), c.getFgColor(), c.getBgColor(), ...flags]);
                }
            }
            if (cells.length) lines.push([y, cells]);
        }
        const modes = term.modes;
        states.push({
            lines,
            buffer: screen.type,
            paste: modes.bracketedPasteMode,
            cursor: [screen.cursorX, screen.cursorY, visible],
        });
    }
    term.dispose();
    return states;
}

async function tty(command) {
    const chunks = JSON.parse(
        execFileSync('python3', ['terminal.py', ...command], { encoding: 'utf8', timeout: 15000 })
    );
    return terminal(chunks, 40);
}

function emit(name, reference, actual) {
    process.stdout.write(
        [name, JSON.stringify(reference), JSON.stringify(actual)].join('\t') + '\n'
    );
}

async function compare() {
    const catalog = process.argv[3].split(' ');
    for (const name of Object.keys(ink)) {
        if (!catalog.includes(name)) throw Error('Unmapped Ink export ' + name);
    }
    const pkg = JSON.parse(readFileSync('node_modules/ink/package.json', 'utf8'));
    if (pkg.version !== '8.0.0') throw Error('Expected Ink 8.0.0');
    const windows = [[113, 41], [0, 0], [97, 0], [0, 39]].map(([columns, rows]) => {
        const options = {
            env: { ...process.env, COLUMNS: String(columns), LINES: String(rows) },
            encoding: 'utf8',
            timeout: 8000,
        };
        return [
            execFileSync(process.execPath, ['compare.mjs', 'window'], options),
            execFileSync(binary, ['window'], options),
        ];
    });
    emit('width', await width(observe), rust('width'));
    emit('refs', await refs(), rust('refs'));
    emit('geometry', await geometry(observe), rust('geometry'));
    emit('window', windows.map(([js]) => js), windows.map(([, rs]) => rs));
    const levels = ['0', '1', '2', '3'].map((level) => {
        const options = { env: { ...process.env, FORCE_COLOR: level }, encoding: 'utf8', timeout: 8000 };
        return [
            execFileSync(process.execPath, ['compare.mjs', 'depth'], options),
            execFileSync(binary, ['depth'], options),
        ];
    });
    emit(
        'palette',
        await terminal([await palette(observe)]),
        await terminal([rust('palette')]),
    );
    emit('depth', levels.map(([js]) => js), levels.map(([, rs]) => rs));
    for (const [name, fixture] of Object.entries(renderCases)) {
        const styled = ['borders', 'spans', 'escapes'].includes(name);
        const render = async (s) => (styled ? terminal([s]) : s.normalize('NFC'));
        emit(name, await render(fixture()), await render(rust(name)));
    }
    emit(
        'border-colors',
        await terminal([await borderColors()]),
        await terminal([rust('border-colors')]),
    );
    emit('scheduler', await scheduler(observe, controlledClock), rust('scheduler'));
    for (const fn of [metrics, keys, focus, clock, custom, insets]) emit(fn.name, await fn(), rust(fn.name));
    emit(
        'accessibility',
        (await observe(h(Accessible), { isScreenReaderEnabled: true })).out,
        rust('accessibility')
    );
    emit('static-items', await staticItems(observe), rust('static-items'));
    emit('states', await readerStates(observe), rust('states'));
    emit('roles', await roles(observe), rust('roles'));
    emit('labels', await labels(observe), rust('labels'));
    await readerModes();
    emit('reader-live', ...await readerLive(observe, rust));
    emit('writers', ...await writers(observe, terminal, rust));
    await kitty();
    for (const name of ['static', 'debug', 'inline', 'alternate']) {
        const analyze = async (bytes) => {
            if (name === 'static' || name === 'debug') return bytes;
            if (name === 'inline' && bytes.split('\0')[3].includes('count='))
                throw Error('repeated incremental prefix');
            return [
                await terminal(bytes.split('\0')),
                (bytes.match(/job0/g) ?? []).length,
                bytes.includes('\x1b[?25h'),
            ];
        };
        emit(name, await analyze(await jobs(name)), await analyze(rust(name)));
    }
    emit('incremental', await changes(await incremental()), await changes(rust('incremental')));
    emit(
        'host-mode',
        await hostModes([process.execPath, 'compare.mjs', 'host-mode']),
        await hostModes([binary, 'host-mode'])
    );
    emit('initial-streams', await initialStreams(), rust('initial-streams'));
    emit('streams', await streams(), rust('streams'));
    await compareFrames();
    emit('exit', await exits(), rust('exit'));
    emit('suspense', await suspense(), rust('suspense'));
    emit('raw', await raw(observe), rust('raw'));
    emit('tty', await tty([process.execPath, 'compare.mjs', 'tty']), await tty([binary, 'tty']));
}

if (binary === 'depth') {
    process.stdout.write(depth());
} else if (binary === 'window') {
    process.stdout.write(await windowSize());
} else if (binary === 'tty') {
    const app = render(h(Interactive), { interactive: true, kittyKeyboard: { mode: 'disabled' } });
    await app.waitUntilExit();
} else if (binary === 'host-mode') {
    const mode = process.argv[3];
    const options = mode === 'auto' ? {} : { interactive: mode === 'on' };
    const session = render(text('ready'), { patchConsole: false, ...options });
    await session.waitUntilRenderFlush();
    session.unmount();
    await session.waitUntilExit();
} else {
    await compare();
}
