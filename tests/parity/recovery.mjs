import { PassThrough } from 'node:stream';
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

function makeFaultStreams(stdoutIsTty = true) {
    const rawTransitions = [];
    const faults = {
        failDisableOnce: false,
        failEnableOnce: false,
        failNextWrite: false,
        failAllWrites: false,
    };
    const stdin = Object.assign(new PassThrough(), {
        isTTY: true,
        isRaw: false,
        setRawMode(on) {
            if (!on && faults.failDisableOnce) {
                faults.failDisableOnce = false;
                rawTransitions.push('off:err');
                throw new Error('pause-raw-failed');
            }
            if (on && faults.failEnableOnce) {
                faults.failEnableOnce = false;
                rawTransitions.push('on:err');
                throw new Error('resume-raw-failed');
            }
            this.isRaw = on;
            rawTransitions.push(on ? 'on' : 'off');
        },
    });
    const stdout = Object.assign(new PassThrough(), {
        columns: 30,
        rows: 10,
        isTTY: stdoutIsTty,
    });
    const origWrite = stdout.write.bind(stdout);
    stdout.write = (chunk, ...args) => {
        if (faults.failAllWrites) {
            throw new Error('closed-stdout');
        }
        if (faults.failNextWrite) {
            faults.failNextWrite = false;
            throw new Error('suspend-write-failed');
        }
        return origWrite(chunk, ...args);
    };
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
        faults,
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

function summarizeState(state) {
    return {
        lines: state.lines,
        buffer: state.buffer,
        paste: state.paste,
        cursor: state.cursor,
    };
}

async function runSyncCallbackError(terminal) {
    const streams = makeFaultStreams(true);
    const chunks = [];
    const snapshots = [];
    let error = '';
    let isRawAfterFail = false;
    let controls = null;

    const record = (label) => {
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
        controls = { app, writeOut, writeErr, setStep };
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
    record('mounted');

    try {
        await controls.app.suspendTerminal(() => {
            record('during-fail');
            controls.writeOut('drop-sync-out\n');
            controls.writeErr('drop-sync-err\n');
            controls.setStep(1);
            throw new Error('sync-boom');
        });
    } catch (caught) {
        error = caught.message;
    }
    isRawAfterFail = streams.stdin.isRaw;
    controls.writeOut('post-sync\n');
    await instance.waitUntilRenderFlush();
    record('after-fail');

    streams.stdin.write('k');
    await new Promise((r) => setTimeout(r, 10));
    await instance.waitUntilRenderFlush();
    record('after-k');

    await controls.app.suspendTerminal(() => {
        controls.setStep(2);
    });
    await instance.waitUntilRenderFlush();
    record('after-followup');

    instance.unmount();
    await instance.waitUntilExit();
    record('unmount');

    return {
        error,
        isRawAfterFail,
        isRawAfterUnmount: streams.stdin.isRaw,
        err: streams.takeErr(),
        snapshots,
        states: (await terminal(chunks, 30)).map(summarizeState),
    };
}

async function runAsyncCallbackError(terminal) {
    const streams = makeFaultStreams(true);
    const chunks = [];
    const snapshots = [];
    const gate = Promise.withResolvers();
    let error = '';
    let isRawAfterFail = false;
    let controls = null;

    const record = (label) => {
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
        const { setCursorPosition } = useCursor();
        setCursorPosition({ x: 1, y: 0 });
        usePaste(() => {});
        useInput((ch) => {
            setKeys((prev) => prev + ch);
        });
        controls = { app, writeOut, writeErr, setPhase };
        return h(Text, null, `phase=${phase} keys=${keys}`);
    }

    const instance = render(h(Scene), {
        stdin: streams.stdin,
        stdout: streams.stdout,
        stderr: streams.stderr,
        interactive: true,
        alternateScreen: false,
        patchConsole: false,
        maxFps: 1000,
        kittyKeyboard: {
            mode: 'enabled',
            flags: ['disambiguateEscapeCodes'],
        },
    });
    await instance.waitUntilRenderFlush();
    record('mounted');

    const pending = controls.app
        .suspendTerminal(async () => {
            record('async-entered');
            controls.writeOut('drop-async-out\n');
            controls.writeErr('drop-async-err\n');
            controls.setPhase('mid');
            await gate.promise;
            controls.setPhase('failed');
            throw new Error('async-boom');
        })
        .catch((caught) => {
            error = caught.message;
        });

    await new Promise((r) => setTimeout(r, 15));
    streams.stdin.write('x');
    await new Promise((r) => setTimeout(r, 10));
    const childRead = String(streams.stdin.read() ?? '');
    await instance.waitUntilRenderFlush();
    const midLeak = `${streams.takeOut().length}:${streams.takeErr().length}`;

    gate.resolve();
    await pending;
    isRawAfterFail = streams.stdin.isRaw;
    controls.writeOut('post-async\n');
    await instance.waitUntilRenderFlush();
    record('after-async-fail');

    streams.stdin.write('z');
    await new Promise((r) => setTimeout(r, 10));
    await instance.waitUntilRenderFlush();
    record('after-z');

    await controls.app.suspendTerminal(() => {
        controls.setPhase('ok');
    });
    await instance.waitUntilRenderFlush();
    record('after-followup');

    instance.unmount();
    await instance.waitUntilExit();
    record('unmount');

    return {
        error,
        childRead,
        midLeak,
        isRawAfterFail,
        isRawAfterUnmount: streams.stdin.isRaw,
        err: streams.takeErr(),
        snapshots,
        states: (await terminal(chunks, 30)).map(summarizeState),
    };
}

async function runBeginSuspendRawFail(terminal) {
    const streams = makeFaultStreams(true);
    const chunks = [];
    let bodyRan = false;
    let error = '';
    let controls = null;

    function Scene() {
        const app = useApp();
        const [step, setStep] = useState(0);
        const [keys, setKeys] = useState('');
        const { setCursorPosition } = useCursor();
        setCursorPosition({ x: 1, y: 0 });
        usePaste(() => {});
        useInput((ch) => {
            setKeys((prev) => prev + ch);
        });
        controls = { app, setStep };
        return h(Text, null, `step=${step} keys=${keys}`);
    }

    const instance = render(h(Scene), {
        stdin: streams.stdin,
        stdout: streams.stdout,
        stderr: streams.stderr,
        interactive: true,
        alternateScreen: false,
        patchConsole: false,
        maxFps: 1000,
    });
    await instance.waitUntilRenderFlush();
    chunks.push(streams.takeOut());

    streams.faults.failDisableOnce = true;
    try {
        await controls.app.suspendTerminal(() => {
            bodyRan = true;
        });
    } catch (caught) {
        error = caught.message;
    }
    const isRawAfterFail = streams.stdin.isRaw;
    const rawAfterFail = [...streams.rawTransitions];

    controls.setStep(1);
    await new Promise((r) => setTimeout(r, 10));
    await instance.waitUntilRenderFlush();
    chunks.push(streams.takeOut());

    streams.stdin.write('a');
    await new Promise((r) => setTimeout(r, 10));
    await instance.waitUntilRenderFlush();
    chunks.push(streams.takeOut());

    await controls.app.suspendTerminal(() => {
        controls.setStep(2);
    });
    await instance.waitUntilRenderFlush();
    chunks.push(streams.takeOut());

    instance.unmount();
    await instance.waitUntilExit();
    chunks.push(streams.takeOut());

    return {
        error,
        bodyRan,
        isRawAfterFail,
        isRawAfterUnmount: streams.stdin.isRaw,
        rawAfterFail,
        rawAfterUnmount: [...streams.rawTransitions],
        states: (await terminal(chunks, 30)).map(summarizeState),
    };
}

async function runBeginSuspendWriteFail(terminal) {
    const streams = makeFaultStreams(true);
    const chunks = [];
    let bodyRan = false;
    let error = '';
    let controls = null;

    function Scene() {
        const app = useApp();
        const [step, setStep] = useState(0);
        const [keys, setKeys] = useState('');
        const { setCursorPosition } = useCursor();
        setCursorPosition({ x: 1, y: 0 });
        usePaste(() => {});
        useInput((ch) => {
            setKeys((prev) => prev + ch);
        });
        controls = { app, setStep };
        return h(Text, null, `step=${step} keys=${keys}`);
    }

    const instance = render(h(Scene), {
        stdin: streams.stdin,
        stdout: streams.stdout,
        stderr: streams.stderr,
        interactive: true,
        alternateScreen: false,
        patchConsole: false,
        maxFps: 1000,
    });
    await instance.waitUntilRenderFlush();
    chunks.push(streams.takeOut());

    streams.faults.failNextWrite = true;
    try {
        await controls.app.suspendTerminal(() => {
            bodyRan = true;
        });
    } catch (caught) {
        error = caught.message;
    }
    const isRawAfterFail = streams.stdin.isRaw;

    controls.setStep(1);
    await new Promise((r) => setTimeout(r, 10));
    await instance.waitUntilRenderFlush();
    chunks.push(streams.takeOut());

    streams.stdin.write('b');
    await new Promise((r) => setTimeout(r, 10));
    await instance.waitUntilRenderFlush();
    chunks.push(streams.takeOut());

    await controls.app.suspendTerminal(() => {
        controls.setStep(2);
    });
    await instance.waitUntilRenderFlush();
    chunks.push(streams.takeOut());

    instance.unmount();
    await instance.waitUntilExit();
    chunks.push(streams.takeOut());

    return {
        error,
        bodyRan,
        isRawAfterFail,
        isRawAfterUnmount: streams.stdin.isRaw,
        states: (await terminal(chunks, 30)).map(summarizeState),
    };
}

async function runEndSuspendRawFail(terminal) {
    const streams = makeFaultStreams(true);
    const chunks = [];
    let error = '';
    let controls = null;

    function Scene() {
        const app = useApp();
        const [step, setStep] = useState(0);
        const [keys, setKeys] = useState('');
        const { setCursorPosition } = useCursor();
        setCursorPosition({ x: 1, y: 0 });
        useInput((ch) => {
            setKeys((prev) => prev + ch);
        });
        controls = { app, setStep };
        return h(Text, null, `step=${step} keys=${keys}`);
    }

    const instance = render(h(Scene), {
        stdin: streams.stdin,
        stdout: streams.stdout,
        stderr: streams.stderr,
        interactive: true,
        alternateScreen: false,
        patchConsole: false,
        maxFps: 1000,
    });
    await instance.waitUntilRenderFlush();
    chunks.push(streams.takeOut());

    const handle = await controls.app.suspendTerminal();
    const isRawWhileSuspended = streams.stdin.isRaw;
    chunks.push(streams.takeOut());

    streams.faults.failEnableOnce = true;
    controls.setStep(1);
    try {
        await handle.resume();
    } catch (caught) {
        error = caught.message;
    }
    const isRawAfterFail = streams.stdin.isRaw;

    controls.setStep(2);
    await instance.waitUntilRenderFlush();
    chunks.push(streams.takeOut());

    await controls.app.suspendTerminal(() => {
        controls.setStep(3);
    });
    await instance.waitUntilRenderFlush();
    const isRawAfterFollowup = streams.stdin.isRaw;
    chunks.push(streams.takeOut());

    streams.stdin.write('c');
    await new Promise((r) => setTimeout(r, 10));
    await instance.waitUntilRenderFlush();
    chunks.push(streams.takeOut());

    instance.unmount();
    await instance.waitUntilExit();
    chunks.push(streams.takeOut());

    return {
        error,
        isRawWhileSuspended,
        isRawAfterFail,
        isRawAfterFollowup,
        isRawAfterUnmount: streams.stdin.isRaw,
        states: (await terminal(chunks, 30)).map(summarizeState),
    };
}

async function runEndSuspendWriteFail(terminal) {
    const streams = makeFaultStreams(true);
    const chunks = [];
    let error = '';
    let controls = null;

    function Scene() {
        const app = useApp();
        const [step, setStep] = useState(0);
        const [keys, setKeys] = useState('');
        const { setCursorPosition } = useCursor();
        setCursorPosition({ x: 2, y: 0 });
        usePaste(() => {});
        useInput((ch) => {
            setKeys((prev) => prev + ch);
        });
        controls = { app, setStep };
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
        patchConsole: false,
        maxFps: 1000,
        kittyKeyboard: {
            mode: 'enabled',
            flags: ['disambiguateEscapeCodes'],
        },
    });
    await instance.waitUntilRenderFlush();
    chunks.push(streams.takeOut());

    try {
        await controls.app.suspendTerminal(() => {
            chunks.push(streams.takeOut());
            streams.faults.failAllWrites = true;
            controls.setStep(1);
            throw new Error('cb-boom');
        });
    } catch (caught) {
        error = caught.message;
    }
    const isRawAfterFail = streams.stdin.isRaw;
    streams.faults.failAllWrites = false;

    controls.setStep(2);
    await instance.waitUntilRenderFlush();
    streams.stdin.write('d');
    await new Promise((r) => setTimeout(r, 10));
    await instance.waitUntilRenderFlush();
    chunks.push(streams.takeOut());

    await controls.app.suspendTerminal(() => {
        controls.setStep(3);
    });
    await instance.waitUntilRenderFlush();
    chunks.push(streams.takeOut());

    instance.unmount();
    await instance.waitUntilExit();
    chunks.push(streams.takeOut());

    const states = (await terminal(chunks, 30)).map(summarizeState);
    return {
        error,
        isRawAfterFail,
        isRawAfterUnmount: streams.stdin.isRaw,
        nextDrawLines: states[2].lines,
        settledStates: [states[0], states[1], states[3], states[4]],
    };
}

export async function recovery(terminal, rust) {
    const ink = {
        syncCallbackError: await runSyncCallbackError(terminal),
        asyncCallbackError: await runAsyncCallbackError(terminal),
        beginSuspendRawFail: await runBeginSuspendRawFail(terminal),
        beginSuspendWriteFail: await runBeginSuspendWriteFail(terminal),
        endSuspendRawFail: await runEndSuspendRawFail(terminal),
        endSuspendWriteFail: await runEndSuspendWriteFail(terminal),
    };
    const raw = JSON.parse(rust('recovery'));
    const mapStates = async (chunks) => (await terminal(chunks, 30)).map(summarizeState);
    const endWriteStates = await mapStates(raw.endSuspendWriteFail.chunks);
    const actual = {
        syncCallbackError: {
            error: raw.syncCallbackError.error,
            isRawAfterFail: raw.syncCallbackError.isRawAfterFail,
            isRawAfterUnmount: raw.syncCallbackError.isRawAfterUnmount,
            err: raw.syncCallbackError.err,
            snapshots: raw.syncCallbackError.snapshots,
            states: await mapStates(raw.syncCallbackError.chunks),
        },
        asyncCallbackError: {
            error: raw.asyncCallbackError.error,
            childRead: raw.asyncCallbackError.childRead,
            midLeak: raw.asyncCallbackError.midLeak,
            isRawAfterFail: raw.asyncCallbackError.isRawAfterFail,
            isRawAfterUnmount: raw.asyncCallbackError.isRawAfterUnmount,
            err: raw.asyncCallbackError.err,
            snapshots: raw.asyncCallbackError.snapshots,
            states: await mapStates(raw.asyncCallbackError.chunks),
        },
        beginSuspendRawFail: {
            error: raw.beginSuspendRawFail.error,
            bodyRan: raw.beginSuspendRawFail.bodyRan,
            isRawAfterFail: raw.beginSuspendRawFail.isRawAfterFail,
            isRawAfterUnmount: raw.beginSuspendRawFail.isRawAfterUnmount,
            rawAfterFail: raw.beginSuspendRawFail.rawAfterFail,
            rawAfterUnmount: raw.beginSuspendRawFail.rawAfterUnmount,
            states: await mapStates(raw.beginSuspendRawFail.chunks),
        },
        beginSuspendWriteFail: {
            error: raw.beginSuspendWriteFail.error,
            bodyRan: raw.beginSuspendWriteFail.bodyRan,
            isRawAfterFail: raw.beginSuspendWriteFail.isRawAfterFail,
            isRawAfterUnmount: raw.beginSuspendWriteFail.isRawAfterUnmount,
            states: await mapStates(raw.beginSuspendWriteFail.chunks),
        },
        endSuspendRawFail: {
            error: raw.endSuspendRawFail.error,
            isRawWhileSuspended: raw.endSuspendRawFail.isRawWhileSuspended,
            isRawAfterFail: raw.endSuspendRawFail.isRawAfterFail,
            isRawAfterFollowup: raw.endSuspendRawFail.isRawAfterFollowup,
            isRawAfterUnmount: raw.endSuspendRawFail.isRawAfterUnmount,
            states: await mapStates(raw.endSuspendRawFail.chunks),
        },
        endSuspendWriteFail: {
            error: raw.endSuspendWriteFail.error,
            isRawAfterFail: raw.endSuspendWriteFail.isRawAfterFail,
            isRawAfterUnmount: raw.endSuspendWriteFail.isRawAfterUnmount,
            nextDrawLines: endWriteStates[2].lines,
            settledStates: [
                endWriteStates[0],
                endWriteStates[1],
                endWriteStates[3],
                endWriteStates[4],
            ],
        },
    };
    return [ink, actual];
}
