import { PassThrough, Writable } from 'node:stream';
import { createElement as h, useState } from 'react';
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

import { extractModes } from './suspend.mjs';

function makeStreams(stdoutIsTty = true, holdMatch = null) {
    const rawTransitions = [];
    const pendingAck = [];
    let hold = false;
    let out = '';
    let err = '';
    const stdin = Object.assign(new PassThrough(), {
        isTTY: true,
        isRaw: false,
        setRawMode(on) {
            this.isRaw = on;
            rawTransitions.push(on ? 'on' : 'off');
        },
    });
    const stdout = Object.assign(
        new Writable({
            write(chunk, _, done) {
                const text = String(chunk);
                out += text;
                if (hold && holdMatch && text.includes(holdMatch)) {
                    pendingAck.push(done);
                    return;
                }
                done();
            },
        }),
        {
            columns: 30,
            rows: 10,
            isTTY: stdoutIsTty,
        },
    );
    const stderr = new PassThrough();
    stderr.on('data', (chunk) => {
        err += String(chunk);
    });
    return {
        stdin,
        stdout,
        stderr,
        rawTransitions,
        setHold(value) {
            hold = value;
            if (!value) {
                while (pendingAck.length > 0) {
                    pendingAck.shift()();
                }
            }
        },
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

async function catchMessage(fn) {
    try {
        await fn();
        return 'ok';
    } catch (error) {
        return error.message;
    }
}

async function runManualResume(terminal) {
    const streams = makeStreams(true, 'step=1');
    const events = [];
    const nestedErrors = [];
    const chunks = [];
    const snapshots = [];
    const gate = Promise.withResolvers();
    let triggerManual = null;
    let triggerSecond = null;
    let handle1 = null;
    let firstResume = null;
    let pendingWork = Promise.resolve();
    let thirdResumeBytes = -1;
    let staleResumeBytes = -1;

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
        const [step, setStep] = useState(0);
        const [keys, setKeys] = useState('');
        const { setCursorPosition } = useCursor();
        setCursorPosition({ x: 2, y: 0 });
        usePaste(() => {});
        useInput((ch) => {
            setKeys((prev) => prev + ch);
        });
        triggerManual = () => {
            pendingWork = (async () => {
                handle1 = await app.suspendTerminal();
                recordChunk('entered');
                events.push('entered');
                nestedErrors.push(await catchMessage(() => app.suspendTerminal()));
                nestedErrors.push(await catchMessage(() => app.suspendTerminal(() => {})));
                nestedErrors.push(await catchMessage(() => app.suspendTerminal(async () => {})));
                writeOut('drop-manual-out\n');
                writeErr('drop-manual-err\n');
                setStep(1);
                await gate.promise;
                firstResume = handle1.resume();
                const secondResume = handle1.resume();
                await secondResume;
                events.push('second-done');
                await firstResume;
                events.push('first-done');
                const beforeThird = streams.takeOut();
                chunks.push(beforeThird);
                await handle1.resume();
                thirdResumeBytes = streams.takeOut().length;
                events.push('third-done');
                writeOut('post-manual\n');
                setStep(2);
            })();
        };
        triggerSecond = async () => {
            const handle2 = await app.suspendTerminal();
            recordChunk('second-entered');
            const rawBeforeStale = streams.rawTransitions.length;
            await handle1.resume();
            staleResumeBytes = streams.takeOut().length;
            events.push('stale-raw-delta:' + (streams.rawTransitions.length - rawBeforeStale));
            await handle2.resume();
            recordChunk('second-resumed');
        };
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
            flags: ['disambiguateEscapeCodes'],
        },
    });
    await instance.waitUntilRenderFlush();
    recordChunk('mounted');

    triggerManual();
    await new Promise((r) => setTimeout(r, 15));

    streams.stdin.write('x');
    await new Promise((r) => setTimeout(r, 10));
    const childRead = String(streams.stdin.read() ?? '');
    await instance.waitUntilRenderFlush();
    const midLeak = `${streams.takeOut().length}:${streams.takeErr().length}`;

    streams.setHold(true);
    gate.resolve();
    await new Promise((r) => setTimeout(r, 25));
    const eventsBeforeAck = [...events];
    recordChunk('repaint-before-ack');

    streams.setHold(false);
    await pendingWork;
    await instance.waitUntilRenderFlush();
    recordChunk('after-first');

    streams.stdin.write('k');
    await new Promise((r) => setTimeout(r, 10));
    await instance.waitUntilRenderFlush();
    recordChunk('after-k');

    await triggerSecond();
    await instance.waitUntilRenderFlush();

    instance.unmount();
    await instance.waitUntilExit();
    recordChunk('unmount');

    const states = await terminal(chunks, 30);
    return {
        events,
        nestedErrors,
        childRead,
        midLeak,
        eventsBeforeAck,
        thirdResumeBytes,
        staleResumeBytes,
        snapshots,
        err: streams.takeErr(),
        states: states.map((s) => ({
            lines: s.lines,
            buffer: s.buffer,
            paste: s.paste,
            cursor: s.cursor,
        })),
    };
}

async function runScopeDispose(terminal) {
    const streams = makeStreams(true);
    const events = [];
    const chunks = [];
    const snapshots = [];
    const gate1 = Promise.withResolvers();
    const gate2 = Promise.withResolvers();
    let trigger = null;
    let pendingWork = Promise.resolve();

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
        const [step, setStep] = useState(0);
        const [keys, setKeys] = useState('');
        const { setCursorPosition } = useCursor();
        setCursorPosition({ x: 1, y: 0 });
        usePaste(() => {});
        useInput((ch) => {
            setKeys((prev) => prev + ch);
        });
        trigger = () => {
            pendingWork = (async () => {
                {
                    await using _suspension = await app.suspendTerminal();
                    recordChunk('scope1-entered');
                    events.push('scope1-inside');
                    writeOut('drop-scope1\n');
                    setStep(1);
                    await gate1.promise;
                }
                events.push('scope1-exited');
                recordChunk('scope1-restored');
                writeOut('after-scope1\n');

                try {
                    await using _suspension = await app.suspendTerminal();
                    recordChunk('scope2-entered');
                    events.push('scope2-inside');
                    setStep(2);
                    await gate2.promise;
                    throw new Error('abort');
                } catch (error) {
                    events.push('caught:' + error.message);
                }
                recordChunk('scope2-restored');
            })();
        };
        return h(Text, null, `step=${step} keys=${keys}`);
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

    trigger();
    await new Promise((r) => setTimeout(r, 15));
    gate1.resolve();
    await new Promise((r) => setTimeout(r, 25));
    gate2.resolve();
    await pendingWork;
    await instance.waitUntilRenderFlush();

    streams.stdin.write('q');
    await new Promise((r) => setTimeout(r, 10));
    await instance.waitUntilRenderFlush();
    recordChunk('after-q');

    instance.unmount();
    await instance.waitUntilExit();
    recordChunk('unmount');

    const states = await terminal(chunks, 30);
    return {
        events,
        snapshots,
        states: states.map((s) => ({
            lines: s.lines,
            buffer: s.buffer,
            paste: s.paste,
            cursor: s.cursor,
        })),
    };
}

async function runNestedAndEdgeCases() {
    const streams1 = makeStreams(true);
    let app1 = null;
    function Scene1() {
        app1 = useApp();
        useInput(() => {});
        return h(Text, null, 'edge1');
    }
    const inst1 = render(h(Scene1), {
        stdin: streams1.stdin,
        stdout: streams1.stdout,
        stderr: streams1.stderr,
        interactive: true,
        patchConsole: false,
    });
    await inst1.waitUntilRenderFlush();

    let manualInsideCallback = '';
    await app1.suspendTerminal(async () => {
        manualInsideCallback = await catchMessage(() => app1.suspendTerminal());
    });

    const p1 = app1.suspendTerminal();
    const p2 = app1.suspendTerminal();
    const handle = await p1;
    const simultaneousError = await catchMessage(() => p2);
    await handle.resume();

    inst1.unmount();
    await inst1.waitUntilExit();

    const streams2 = makeStreams(false);
    let app2 = null;
    function Scene2() {
        app2 = useApp();
        useInput(() => {});
        return h(Text, null, 'pipe');
    }
    const inst2 = render(h(Scene2), {
        stdin: streams2.stdin,
        stdout: streams2.stdout,
        stderr: streams2.stderr,
        interactive: false,
        patchConsole: false,
    });
    await inst2.waitUntilRenderFlush();
    const pipe1 = await app2.suspendTerminal();
    const pipe2 = await app2.suspendTerminal();
    const pipeRawDuring = [...streams2.rawTransitions];
    await pipe1.resume();
    await pipe2[Symbol.asyncDispose]();
    inst2.unmount();
    await inst2.waitUntilExit();
    const pipeRawAfter = [...streams2.rawTransitions];

    const streams3 = makeStreams(true);
    let app3 = null;
    function Scene3() {
        app3 = useApp();
        useInput(() => {});
        return h(Text, null, 'held');
    }
    const inst3 = render(h(Scene3), {
        stdin: streams3.stdin,
        stdout: streams3.stdout,
        stderr: streams3.stderr,
        interactive: true,
        patchConsole: false,
    });
    await inst3.waitUntilRenderFlush();
    const held = await app3.suspendTerminal();
    const isRawWhileHeld = streams3.stdin.isRaw;
    inst3.unmount();
    await inst3.waitUntilExit();
    streams3.takeOut();
    const isRawAfterUnmount = streams3.stdin.isRaw;
    const rawCountBeforeLate = streams3.rawTransitions.length;
    await held.resume();
    const lateResumeBytes = streams3.takeOut().length;
    const lateResumeRawDelta = streams3.rawTransitions.length - rawCountBeforeLate;
    const isRawAfterLateResume = streams3.stdin.isRaw;

    return {
        manualInsideCallback,
        simultaneousError,
        pipeRawDuring,
        pipeRawAfter,
        isRawWhileHeld,
        isRawAfterUnmount,
        lateResumeBytes,
        lateResumeRawDelta,
        isRawAfterLateResume,
    };
}

export async function resume(terminal, rust) {
    const ink = {
        manualResume: await runManualResume(terminal),
        scopeDispose: await runScopeDispose(terminal),
        edges: await runNestedAndEdgeCases(),
    };
    const raw = JSON.parse(rust('resume'));
    const actual = {
        manualResume: {
            events: raw.manualResume.events,
            nestedErrors: raw.manualResume.nestedErrors,
            childRead: raw.manualResume.childRead,
            midLeak: raw.manualResume.midLeak,
            eventsBeforeAck: raw.manualResume.eventsBeforeAck,
            thirdResumeBytes: raw.manualResume.thirdResumeBytes,
            staleResumeBytes: raw.manualResume.staleResumeBytes,
            snapshots: raw.manualResume.snapshots,
            err: raw.manualResume.err,
            states: (await terminal(raw.manualResume.chunks, 30)).map((s) => ({
                lines: s.lines,
                buffer: s.buffer,
                paste: s.paste,
                cursor: s.cursor,
            })),
        },
        scopeDispose: {
            events: raw.scopeDispose.events,
            snapshots: raw.scopeDispose.snapshots,
            states: (await terminal(raw.scopeDispose.chunks, 30)).map((s) => ({
                lines: s.lines,
                buffer: s.buffer,
                paste: s.paste,
                cursor: s.cursor,
            })),
        },
        edges: raw.edges,
    };
    return [ink, actual];
}
