import { PassThrough } from 'node:stream';
import { createElement as h, useEffect, useState } from 'react';
import {
    Box,
    Static,
    Text,
    render,
    useApp,
    useCursor,
    useInput,
    usePaste,
    useStderr,
    useStdout,
} from 'ink';

export function extractModes(bytes) {
    return {
        kitty: Array.from(bytes.matchAll(/\x1b\[([<>]\d*)u/g), (m) => m[1]),
        paste: Array.from(bytes.matchAll(/\x1b\[\?2004([hl])/g), (m) =>
            m[1] === 'h' ? 'on' : 'off',
        ),
        alt: Array.from(bytes.matchAll(/\x1b\[\?1049([hl])/g), (m) =>
            m[1] === 'h' ? 'enter' : 'exit',
        ),
    };
}

function makeStreams(stdoutIsTty = true) {
    const rawTransitions = [];
    const stdin = Object.assign(new PassThrough(), {
        isTTY: true,
        isRaw: false,
        setRawMode(on) {
            this.isRaw = on;
            rawTransitions.push(on ? 'on' : 'off');
        },
    });
    const stdout = Object.assign(new PassThrough(), {
        columns: 30,
        rows: 10,
        isTTY: stdoutIsTty,
    });
    const stderr = new PassThrough();
    let out = '';
    let err = '';
    stdout.on('data', (chunk) => {
        out += String(chunk);
    });
    stderr.on('data', (chunk) => {
        err += String(chunk);
    });
    return {
        stdin,
        stdout,
        stderr,
        rawTransitions,
        takeOut() {
            const chunk = out;
            out = '';
            return chunk;
        },
        takeErr() {
            const chunk = err;
            err = '';
            return chunk;
        },
    };
}

async function runSyncAlt(terminal) {
    const streams = makeStreams(true);
    const events = [];
    const chunks = [];
    const snapshots = [];
    let totalErr = '';
    let pendingSuspend = Promise.resolve();

    const recordChunk = (label) => {
        const out = streams.takeOut();
        totalErr += streams.takeErr();
        chunks.push(out);
        snapshots.push({
            label,
            raw: [...streams.rawTransitions],
            modes: extractModes(out),
        });
        return out;
    };

    function Scene() {
        const app = useApp();
        const { write: writeOut } = useStdout();
        const { write: writeErr } = useStderr();
        const [step, setStep] = useState(0);
        const [keys, setKeys] = useState('');
        const { setCursorPosition } = useCursor();
        setCursorPosition({ x: 2, y: 0 });
        usePaste(() => {});
        useInput((ch) => {
            if (ch === 's') {
                writeOut('pre-sync\n');
                writeErr('pre-err\n');
                pendingSuspend = app
                    .suspendTerminal(() => {
                        const entered = recordChunk('during-sync');
                        events.push('pre-seen:' + entered.includes('pre-sync'));
                        events.push('sync-body');
                        writeOut('drop-sync-out\n');
                        writeErr('drop-sync-err\n');
                        setStep(1);
                        const leaked = streams.takeOut() + streams.takeErr();
                        events.push('sync-leak:' + leaked.length);
                    })
                    .then(() => {
                        events.push('sync-after');
                        writeOut('post-sync\n');
                    });
                return;
            }
            setKeys((prev) => prev + ch);
        });
        return h(
            Box,
            { flexDirection: 'column' },
            h(Static, { items: ['hist0'] }, (item) => h(Text, { key: item }, item)),
            h(Text, null, `step=${step} keys=${keys}`),
        );
    }

    const instance = render(h(Scene), {
        stdin: streams.stdin,
        stdout: streams.stdout,
        stderr: streams.stderr,
        interactive: true,
        alternateScreen: true,
        incrementalRendering: true,
        patchConsole: false,
        maxFps: 1000,
        kittyKeyboard: {
            mode: 'enabled',
            flags: ['disambiguateEscapeCodes', 'reportEventTypes'],
        },
    });
    await instance.waitUntilRenderFlush();
    recordChunk('mounted');

    streams.stdin.write('k');
    await new Promise((r) => setTimeout(r, 10));
    await instance.waitUntilRenderFlush();
    recordChunk('after-k');

    streams.stdin.write('s');
    await new Promise((r) => setTimeout(r, 10));
    await pendingSuspend;
    await instance.waitUntilRenderFlush();
    recordChunk('resumed-sync');

    streams.stdin.write('m');
    await new Promise((r) => setTimeout(r, 10));
    await instance.waitUntilRenderFlush();
    recordChunk('after-m');

    instance.unmount();
    await instance.waitUntilExit();
    recordChunk('unmount');

    const states = await terminal(chunks, 30);
    return {
        events,
        snapshots,
        err: totalErr,
        states: states.map((s) => ({
            lines: s.lines,
            buffer: s.buffer,
            paste: s.paste,
            cursor: s.cursor,
        })),
    };
}

async function runAsyncInline(terminal) {
    const streams = makeStreams(true);
    const events = [];
    const chunks = [];
    const snapshots = [];
    const gate = Promise.withResolvers();
    let controls = null;
    let pendingSuspend = Promise.resolve();

    const recordChunk = (label) => {
        const out = streams.takeOut();
        chunks.push(out);
        snapshots.push({
            label,
            raw: [...streams.rawTransitions],
            modes: extractModes(out),
        });
        return out;
    };

    function Scene() {
        const app = useApp();
        const { write: writeOut } = useStdout();
        const { write: writeErr } = useStderr();
        const [phase, setPhase] = useState('init');
        const [keys, setKeys] = useState('');
        const [done, setDone] = useState(false);
        const [pasteOn, setPasteOn] = useState(true);
        const { setCursorPosition } = useCursor();
        setCursorPosition({ x: 1, y: 0 });
        usePaste(() => {}, { isActive: pasteOn });
        controls = { writeOut, writeErr, setPhase, setPasteOn };
        useInput((ch) => {
            if (ch === 'a') {
                pendingSuspend = app
                    .suspendTerminal(async () => {
                        recordChunk('async-entered');
                        events.push('async-start');
                        writeOut('drop-async-1\n');
                        writeErr('drop-err-1\n');
                        setPhase('mid');
                        await gate.promise;
                        events.push('async-end');
                        writeOut('drop-async-3\n');
                        setPhase('final');
                    })
                    .then(() => {
                        events.push('async-after');
                        writeOut('after-async\n');
                        setDone(true);
                    });
                return;
            }
            setKeys((prev) => prev + ch);
        });
        return h(Text, null, `phase=${phase} keys=${keys} done=${done}`);
    }

    const instance = render(h(Scene), {
        stdin: streams.stdin,
        stdout: streams.stdout,
        stderr: streams.stderr,
        interactive: true,
        alternateScreen: false,
        incrementalRendering: false,
        patchConsole: false,
        maxFps: 1000,
        kittyKeyboard: {
            mode: 'enabled',
            flags: ['disambiguateEscapeCodes'],
        },
    });
    await instance.waitUntilRenderFlush();
    recordChunk('mounted');

    streams.stdin.write('a');
    await new Promise((r) => setTimeout(r, 15));
    await instance.waitUntilRenderFlush();

    streams.stdin.write('x');
    await new Promise((r) => setTimeout(r, 10));
    const childRead = String(streams.stdin.read() ?? '');
    events.push('child:' + childRead);

    controls.writeOut('drop-async-2\n');
    controls.writeErr('drop-err-2\n');
    controls.setPasteOn(false);
    controls.setPhase('late');
    await new Promise((r) => setTimeout(r, 15));
    await instance.waitUntilRenderFlush();
    const midOut = streams.takeOut();
    const midErr = streams.takeErr();
    events.push(`mid-leak:${midOut.length}:${midErr.length}`);

    gate.resolve();
    await pendingSuspend;
    await instance.waitUntilRenderFlush();
    recordChunk('resumed-async');

    streams.stdin.write('z');
    await new Promise((r) => setTimeout(r, 10));
    await instance.waitUntilRenderFlush();
    recordChunk('after-z');

    instance.unmount();
    await instance.waitUntilExit();
    recordChunk('unmount');

    const states = await terminal(chunks, 30);
    const err = streams.takeErr();
    return {
        events,
        snapshots,
        err,
        states: states.map((s) => ({
            lines: s.lines,
            buffer: s.buffer,
            paste: s.paste,
            cursor: s.cursor,
        })),
    };
}

async function runNonInteractive() {
    const streams = makeStreams(false);
    const events = [];
    const gate = Promise.withResolvers();
    let trigger = null;

    function Scene() {
        const app = useApp();
        const { write: writeOut } = useStdout();
        const [step, setStep] = useState(0);
        useInput(() => {});
        usePaste(() => {});
        useEffect(() => {
            trigger = async () => {
                await app.suspendTerminal(() => {
                    events.push('pipe-sync:' + streams.rawTransitions.join(','));
                    writeOut('pipe-sync\n');
                    setStep(1);
                });
                await app.suspendTerminal(async () => {
                    events.push('pipe-async-start:' + streams.rawTransitions.join(','));
                    writeOut('pipe-async\n');
                    await gate.promise;
                    setStep(2);
                    events.push('pipe-async-end:' + streams.rawTransitions.join(','));
                });
                events.push('pipe-done');
            };
        }, [app, writeOut]);
        return h(Text, null, `step=${step}`);
    }

    const instance = render(h(Scene), {
        stdin: streams.stdin,
        stdout: streams.stdout,
        stderr: streams.stderr,
        interactive: false,
        patchConsole: false,
    });
    await instance.waitUntilRenderFlush();
    const work = trigger();
    await new Promise((r) => setTimeout(r, 10));
    gate.resolve();
    await work;
    await instance.waitUntilRenderFlush();
    const rawBeforeUnmount = [...streams.rawTransitions];
    instance.unmount();
    await instance.waitUntilExit();
    return {
        events,
        rawBeforeUnmount,
        rawAfterUnmount: [...streams.rawTransitions],
        out: streams.takeOut(),
        err: streams.takeErr(),
    };
}

async function runReaderSuspend() {
    const streams = makeStreams(true);
    const events = [];
    const gate = Promise.withResolvers();
    let trigger = null;

    function Scene() {
        const app = useApp();
        const { write: writeOut } = useStdout();
        const [step, setStep] = useState(0);
        trigger = () =>
            app
                .suspendTerminal(async () => {
                    events.push('reader-start');
                    writeOut('drop-reader\n');
                    setStep(1);
                    await gate.promise;
                    events.push('reader-end');
                })
                .then(() => {
                    events.push('reader-after');
                });
        return h(Text, null, `spoken ${step}`);
    }

    const instance = render(h(Scene), {
        stdin: streams.stdin,
        stdout: streams.stdout,
        stderr: streams.stderr,
        interactive: true,
        isScreenReaderEnabled: true,
        patchConsole: false,
    });
    await instance.waitUntilRenderFlush();
    const mounted = streams.takeOut();

    const work = trigger();
    await new Promise((r) => setTimeout(r, 10));
    const entered = streams.takeOut();
    await new Promise((r) => setTimeout(r, 10));
    const mid = streams.takeOut();
    gate.resolve();
    await work;
    await instance.waitUntilRenderFlush();
    const resumed = streams.takeOut();

    instance.unmount();
    await instance.waitUntilExit();
    return {
        events,
        mountedContainsSpoken0: mounted.includes('spoken 0'),
        enteredHasShowCursor: entered.includes('\x1b[?25h'),
        midEmpty: mid.length === 0,
        resumedContainsSpoken1: resumed.includes('spoken 1'),
        resumedHasDropped: resumed.includes('drop-reader'),
    };
}

export async function suspend(terminal, rust) {
    const ink = {
        syncAlt: await runSyncAlt(terminal),
        asyncInline: await runAsyncInline(terminal),
        nonInteractive: await runNonInteractive(),
        reader: await runReaderSuspend(),
    };
    const raw = JSON.parse(rust('suspend'));
    const actual = {
        syncAlt: {
            events: raw.syncAlt.events,
            snapshots: raw.syncAlt.snapshots,
            err: raw.syncAlt.err,
            states: (await terminal(raw.syncAlt.chunks, 30)).map((s) => ({
                lines: s.lines,
                buffer: s.buffer,
                paste: s.paste,
                cursor: s.cursor,
            })),
        },
        asyncInline: {
            events: raw.asyncInline.events,
            snapshots: raw.asyncInline.snapshots,
            err: raw.asyncInline.err,
            states: (await terminal(raw.asyncInline.chunks, 30)).map((s) => ({
                lines: s.lines,
                buffer: s.buffer,
                paste: s.paste,
                cursor: s.cursor,
            })),
        },
        nonInteractive: raw.nonInteractive,
        reader: raw.reader,
    };
    return [ink, actual];
}
