import { PassThrough } from 'node:stream';
import { setTimeout as delay } from 'node:timers/promises';
import { createElement as h, useEffect, useRef, useState } from 'react';
import { Text, render, useInput } from 'ink';

function makeStdin() {
    const raw = [];
    const stdin = Object.assign(new PassThrough(), {
        isTTY: true,
        setRawMode(on) {
            raw.push(Boolean(on));
            this.isRaw = Boolean(on);
        },
    });
    return { stdin, raw };
}

function makeStdout(columns, rows) {
    let buffer = '';
    const stdout = Object.assign(new PassThrough(), {
        isTTY: true,
        columns,
        rows,
    });
    stdout.on('data', (chunk) => {
        buffer += chunk;
    });
    return {
        stdout,
        take() {
            const out = buffer;
            buffer = '';
            return out;
        },
    };
}

function makeStderr() {
    let buffer = '';
    const stderr = new PassThrough();
    stderr.on('data', (chunk) => {
        buffer += chunk;
    });
    return {
        stderr,
        read() {
            return buffer;
        },
    };
}

function CounterView({ label, events }) {
    const [count, setCount] = useState(() => {
        events.push(`init:counter:${label}`);
        return 0;
    });
    const idRef = useRef(label);
    useEffect(() => () => events.push(`drop:counter:${idRef.current}`), []);
    useInput((input) => {
        if (input === '+') {
            setCount((prev) => {
                const next = prev + 1;
                events.push(`key:counter:${label}:${next}`);
                return next;
            });
        }
    });
    return h(Text, null, `C:${label}:${count}`);
}

function OtherView({ tag, events }) {
    const [count, setCount] = useState(() => {
        events.push(`init:other:${tag}`);
        return 0;
    });
    const idRef = useRef(tag);
    useEffect(() => () => events.push(`drop:other:${idRef.current}`), []);
    useInput((input) => {
        if (input === '+') {
            setCount((prev) => {
                const next = prev + 1;
                events.push(`key:other:${tag}:${next}`);
                return next;
            });
        }
    });
    return h(Text, null, `O:${tag}:${count}`);
}

async function runDebugScenario() {
    const out = makeStdout(30, 10);
    const err1 = makeStderr();
    const err2 = makeStderr();
    const err3 = makeStderr();
    const in1 = makeStdin();
    const in2 = makeStdin();
    const in3 = makeStdin();
    const events = [];
    const chunks = [];

    const optsDebug = {
        stdout: out.stdout,
        interactive: true,
        debug: true,
        patchConsole: false,
        kittyKeyboard: { mode: 'disabled' },
    };
    const optsIgnored = {
        stdout: out.stdout,
        interactive: false,
        debug: false,
        patchConsole: false,
        kittyKeyboard: { mode: 'disabled' },
    };

    const first = render(h(CounterView, { label: 'a', events }), {
        ...optsDebug,
        stdin: in1.stdin,
        stderr: err1.stderr,
    });
    await delay(10);
    chunks.push(out.take());

    in1.stdin.write('+');
    await delay(10);
    chunks.push(out.take());

    const second = render(h(CounterView, { label: 'b', events }), {
        ...optsIgnored,
        stdin: in2.stdin,
        stderr: err2.stderr,
    });
    await delay(10);
    chunks.push(out.take());

    in1.stdin.write('+');
    await delay(10);
    chunks.push(out.take());

    in2.stdin.write('+');
    await delay(10);
    chunks.push(out.take());

    first.rerender(h(CounterView, { label: 'c', events }));
    await delay(10);
    chunks.push(out.take());

    second.rerender(h(CounterView, { key: 'reset', label: 'k', events }));
    await delay(10);
    chunks.push(out.take());

    in1.stdin.write('+');
    await delay(10);
    chunks.push(out.take());

    first.rerender(h(OtherView, { tag: 'x', events }));
    await delay(10);
    chunks.push(out.take());

    in1.stdin.write('+');
    await delay(10);
    chunks.push(out.take());

    second.cleanup();
    await delay(10);
    chunks.push(out.take());

    first.cleanup();
    second.cleanup();
    await delay(10);
    chunks.push(out.take());

    in1.stdin.write('+');
    await delay(10);
    chunks.push(out.take());

    const exit1 = (await first.waitUntilExit()) === undefined ? 'empty' : 'other';

    const third = render(h(CounterView, { label: 'fresh', events }), {
        ...optsDebug,
        stdin: in3.stdin,
        stderr: err3.stderr,
    });
    await delay(10);
    chunks.push(out.take());

    in1.stdin.write('+');
    in3.stdin.write('+');
    await delay(10);
    chunks.push(out.take());

    third.cleanup();
    await delay(10);
    chunks.push(out.take());

    const exit3 = (await third.waitUntilExit()) === undefined ? 'empty' : 'other';

    const fmtBools = (items) => items.map((v) => (v ? '1' : '0')).join(',');
    return [
        chunks.join('\x02'),
        events.join(','),
        `${fmtBools(in1.raw)}|${fmtBools(in2.raw)}|${fmtBools(in3.raw)}`,
        `${err1.read()}|${err2.read()}`,
        `${exit1}|${exit3}`,
    ].join('\x01');
}

async function runInteractiveScenario() {
    const out = makeStdout(20, 10);
    const in1 = makeStdin();
    const in2 = makeStdin();
    const in3 = makeStdin();
    const events = [];
    const checkpoints = [];

    const opts = {
        stdout: out.stdout,
        interactive: true,
        debug: false,
        maxFps: 1000,
        patchConsole: false,
        kittyKeyboard: { mode: 'disabled' },
    };

    const first = render(h(CounterView, { label: 't1', events }), {
        ...opts,
        stdin: in1.stdin,
    });
    await delay(10);
    await first.waitUntilRenderFlush();
    checkpoints.push(out.take());

    in1.stdin.write('+');
    await delay(10);
    await first.waitUntilRenderFlush();
    checkpoints.push(out.take());

    const second = render(h(CounterView, { label: 't2', events }), {
        ...opts,
        stdin: in2.stdin,
    });
    await delay(10);
    await second.waitUntilRenderFlush();
    checkpoints.push(out.take());

    second.clear();
    checkpoints.push(out.take());

    first.rerender(h(CounterView, { label: 't2', events }));
    await delay(10);
    await first.waitUntilRenderFlush();
    checkpoints.push(out.take());

    second.cleanup();
    await second.waitUntilExit();
    checkpoints.push(out.take());

    first.cleanup();
    checkpoints.push(out.take());

    const third = render(h(CounterView, { label: 't3', events }), {
        ...opts,
        stdin: in3.stdin,
    });
    await delay(10);
    await third.waitUntilRenderFlush();
    checkpoints.push(out.take());

    in3.stdin.write('+');
    await delay(10);
    await third.waitUntilRenderFlush();
    checkpoints.push(out.take());

    third.cleanup();
    await third.waitUntilExit();
    checkpoints.push(out.take());

    return [checkpoints.join('\x02'), events.join(',')].join('\x01');
}

async function parsePayload(payload, terminal) {
    const [debugSection, interactiveSection, warnings] = payload.split('\0');
    const [debugChunks, debugEvents, rawTransitions, customStderr, exits] = debugSection.split('\x01');
    const [ttyChunksRaw, ttyEvents] = interactiveSection.split('\x01');
    const ttyChunks = ttyChunksRaw.split('\x02');
    const ttyStates = await terminal(ttyChunks, 20);
    return {
        debug: {
            chunks: debugChunks.split('\x02'),
            events: debugEvents.split(',').filter(Boolean),
            rawTransitions,
            customStderr,
            exits,
        },
        interactive: {
            states: ttyStates,
            silentRepeatCleanup: ttyChunks[6] === '',
            events: ttyEvents.split(',').filter(Boolean),
        },
        warnings,
    };
}

export async function sessions(terminal, rust) {
    let warnings = '';
    const originalWrite = process.stderr.write.bind(process.stderr);
    process.stderr.write = (chunk, encoding, callback) => {
        warnings += typeof chunk === 'string' ? chunk : chunk.toString('utf8');
        if (typeof encoding === 'function') encoding();
        else if (typeof callback === 'function') callback();
        return true;
    };
    let inkPayload;
    try {
        const debug = await runDebugScenario();
        const interactive = await runInteractiveScenario();
        inkPayload = [debug, interactive, warnings].join('\0');
    } finally {
        process.stderr.write = originalWrite;
    }
    const rustPayload = rust('sessions');
    return [
        await parsePayload(inkPayload, terminal),
        await parsePayload(rustPayload, terminal),
    ];
}
