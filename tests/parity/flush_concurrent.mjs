import { PassThrough, Writable } from 'node:stream';
import { createElement as h, Suspense, useEffect } from 'react';
import { render, Text, useApp } from 'ink';

function stripAnsi(text) {
    return text.replace(/\x1b\[[0-9;?]*[A-Za-z]/g, '').trim();
}

function makeWriter(interactive, holdMode = 'content') {
    const events = [];
    const pending = [];
    let hold = false;
    let bytes = '';
    let onPending = null;
    const stdout = Object.assign(
        new Writable({
            write(chunk, _, done) {
                const raw = String(chunk);
                bytes += raw;
                const clean = stripAnsi(raw);
                const isShow = raw.includes('\x1b[?25h');
                const shouldHold =
                    hold &&
                    (holdMode === 'content'
                        ? clean.length > 0
                        : holdMode === 'shutdown-tty'
                          ? isShow || pending.length > 0
                          : raw.length > 0);
                if (holdMode === 'content' && clean) {
                    events.push('W:' + clean);
                }
                if (shouldHold) {
                    const markAck = holdMode === 'content' || pending.length === 0;
                    pending.push(() => {
                        if (markAck) events.push('A');
                        done();
                    });
                    if (onPending) {
                        const notify = onPending;
                        onPending = null;
                        notify();
                    }
                    return;
                }
                if (holdMode === 'content' && clean) {
                    events.push('A');
                }
                done();
            },
        }),
        { isTTY: interactive, columns: 40, rows: 10 },
    );
    const stdin = Object.assign(new PassThrough(), { isTTY: interactive, setRawMode() {} });
    return {
        stdout,
        stdin,
        events,
        setHold(value) {
            hold = value;
        },
        waitForPending() {
            if (pending.length > 0) return Promise.resolve();
            return new Promise((resolve) => {
                onPending = resolve;
            });
        },
        releaseAll() {
            hold = false;
            while (pending.length) pending.shift()();
        },
        getBytes() {
            return bytes;
        },
    };
}

function makeScene(gate, state) {
    function Detail({ active }) {
        if (active && !state.ready) {
            throw gate.promise;
        }
        return h(Text, null, active ? 'ready' : 'idle');
    }

    function View({ active }) {
        const app = useApp();
        state.app = app;
        useEffect(() => {
            return () => {
                state.cleanupRan = true;
                state.cleanupFlush = app.waitUntilRenderFlush().then(() => {
                    state.settled.push('F_CLEANUP');
                });
            };
        }, [app]);
        return h(
            Suspense,
            { fallback: h(Text, null, 'loading') },
            h(Detail, { active }),
        );
    }

    return View;
}

async function runSuspendedCommit(terminal) {
    const io = makeWriter(true, 'content');
    const gate = Promise.withResolvers();
    const state = { ready: false, app: null, cleanupRan: false, cleanupFlush: null, settled: [] };
    const View = makeScene(gate, state);
    const inst = render(h(View, { active: false }), {
        stdin: io.stdin,
        stdout: io.stdout,
        interactive: true,
        concurrent: true,
        patchConsole: false,
        maxFps: 30,
        onRender() {
            io.events.push('C');
        },
    });
    await inst.waitUntilRenderFlush();
    io.events.length = 0;

    const settled = [];
    const fBefore = inst.waitUntilRenderFlush().then(() => {
        settled.push('F_BEFORE');
        io.events.push('F_BEFORE');
    });
    const fApp = state.app.waitUntilRenderFlush().then(() => {
        settled.push('F_APP');
        io.events.push('F_APP');
    });
    inst.rerender(h(View, { active: true }));
    const fAfter = inst.waitUntilRenderFlush().then(() => {
        settled.push('F_AFTER');
        io.events.push('F_AFTER');
    });
    await new Promise((resolve) => setTimeout(resolve, 25));
    const settledBeforeCommit = settled.length;
    io.events.push('BEFORE_COMMIT');

    io.setHold(true);
    const wrote = io.waitForPending();
    state.ready = true;
    gate.resolve();
    await wrote;
    await new Promise((resolve) => setTimeout(resolve, 15));
    const settledBeforeAck = settled.length;
    io.events.push('BEFORE_ACK');
    io.releaseAll();
    await Promise.all([fBefore, fApp, fAfter]);

    const trace = io.events.join(' ');
    inst.unmount();
    await inst.waitUntilExit();
    const [screen] = await terminal([io.getBytes()], 40);
    return ['suspended-commit', settledBeforeCommit, settledBeforeAck, trace, screen.lines];
}

async function runUnmountBeforeMount() {
    const io = makeWriter(true, 'shutdown-tty');
    const settled = [];
    const inst = render(h(Text, null, 'boot'), {
        stdin: io.stdin,
        stdout: io.stdout,
        interactive: true,
        concurrent: true,
        patchConsole: false,
    });
    const exitP = inst.waitUntilExit().then(() => {
        settled.push('EXIT');
        return 'empty';
    });
    const fBefore = inst.waitUntilRenderFlush().then(() => settled.push('F_BEFORE'));
    const settledBeforeUnmount = settled.length;

    io.setHold(true);
    inst.unmount();
    const fDuring = inst.waitUntilRenderFlush().then(() => settled.push('F_DURING'));
    await new Promise((resolve) => setTimeout(resolve, 25));
    const settledBeforeAck = settled.length;
    io.releaseAll();

    const outcome = await exitP;
    await Promise.all([fBefore, fDuring]);
    const exitIdx = settled.indexOf('EXIT');
    const exitBeforeFlushes =
        exitIdx === 0 &&
        ['F_BEFORE', 'F_DURING'].every((tag) => settled.indexOf(tag) > exitIdx);

    let postExitSettled = 0;
    await inst.waitUntilRenderFlush().then(() => {
        postExitSettled++;
    });
    return [
        'unmount-before-mount',
        outcome,
        settledBeforeUnmount,
        settledBeforeAck,
        exitBeforeFlushes,
        settled.length,
        postExitSettled,
    ];
}

async function runUnmountCase(name) {
    const interactive = name !== 'pipe-unmount';
    const io = makeWriter(interactive, interactive ? 'shutdown-tty' : 'pipe');
    const gate = Promise.withResolvers();
    const state = { ready: false, app: null, cleanupRan: false, cleanupFlush: null, settled: [] };
    const View = makeScene(gate, state);
    const inst = render(h(View, { active: false }), {
        stdin: io.stdin,
        stdout: io.stdout,
        interactive,
        concurrent: true,
        patchConsole: false,
    });
    await inst.waitUntilRenderFlush();

    const exitP = inst.waitUntilExit().then(
        () => {
            state.settled.push('EXIT');
            return 'empty';
        },
        (err) => {
            state.settled.push('EXIT');
            return 'err:' + err.message;
        },
    );
    const pendingFlushes = [
        inst.waitUntilRenderFlush().then(() => state.settled.push('F_BEFORE')),
    ];
    const requiredTags = ['F_BEFORE', 'F_CLEANUP', 'F_DURING'];
    if (name === 'suspended-unmount') {
        pendingFlushes.push(state.app.waitUntilRenderFlush().then(() => state.settled.push('F_APP')));
        requiredTags.push('F_APP');
    }
    inst.rerender(h(View, { active: true }));
    await new Promise((resolve) => setTimeout(resolve, 25));
    const settledBeforeUnmount = state.settled.length;

    let settledBeforeAck = 0;
    if (name === 'broken-writer') {
        io.stdout.destroy();
        inst.unmount();
    } else {
        io.setHold(true);
        if (name === 'error-exit') {
            state.app.exit(new Error('boom'));
        } else {
            inst.unmount();
        }
    }
    pendingFlushes.push(inst.waitUntilRenderFlush().then(() => state.settled.push('F_DURING')));
    if (name !== 'broken-writer') {
        await new Promise((resolve) => setTimeout(resolve, 25));
        settledBeforeAck = state.settled.length;
        io.releaseAll();
    }

    const outcome = await exitP;
    await Promise.all([...pendingFlushes, state.cleanupFlush]);
    const exitIdx = state.settled.indexOf('EXIT');
    const exitBeforeFlushes =
        exitIdx === 0 && requiredTags.every((tag) => state.settled.indexOf(tag) > exitIdx);

    let postExitSettled = 0;
    await inst.waitUntilRenderFlush().then(() => {
        postExitSettled++;
    });
    if (name === 'suspended-unmount' || name === 'error-exit') {
        await state.app.waitUntilRenderFlush().then(() => {
            postExitSettled++;
        });
        return [
            name,
            outcome,
            settledBeforeUnmount,
            settledBeforeAck,
            exitBeforeFlushes,
            state.settled.length,
            postExitSettled,
            state.cleanupRan,
        ];
    }
    if (name === 'broken-writer') {
        return [
            name,
            outcome,
            settledBeforeUnmount,
            exitBeforeFlushes,
            state.settled.length,
            postExitSettled,
        ];
    }
    return [
        name,
        outcome,
        settledBeforeUnmount,
        settledBeforeAck,
        exitBeforeFlushes,
        state.settled.length,
        postExitSettled,
    ];
}

export async function flushConcurrent(terminal, rust) {
    const ink = [
        await runSuspendedCommit(terminal),
        await runUnmountCase('suspended-unmount'),
        await runUnmountBeforeMount(),
        await runUnmountCase('error-exit'),
        await runUnmountCase('pipe-unmount'),
        await runUnmountCase('broken-writer'),
    ];

    const raw = rust('flush-concurrent').split('\x01');
    const actual = [];
    for (const entry of raw) {
        const fields = entry.split('\0');
        const name = fields[0];
        if (name === 'suspended-commit') {
            const [, beforeCommit, beforeAck, trace, bytes] = fields;
            const [screen] = await terminal([bytes], 40);
            actual.push([name, Number(beforeCommit), Number(beforeAck), trace, screen.lines]);
        } else if (name === 'suspended-unmount' || name === 'error-exit') {
            const [, outcome, beforeUnmount, beforeAck, exitFirst, settled, postExit, cleanupRan] =
                fields;
            actual.push([
                name,
                outcome,
                Number(beforeUnmount),
                Number(beforeAck),
                exitFirst === 'true',
                Number(settled),
                Number(postExit),
                cleanupRan === 'true',
            ]);
        } else if (name === 'unmount-before-mount' || name === 'pipe-unmount') {
            const [, outcome, beforeUnmount, beforeAck, exitFirst, settled, postExit] = fields;
            actual.push([
                name,
                outcome,
                Number(beforeUnmount),
                Number(beforeAck),
                exitFirst === 'true',
                Number(settled),
                Number(postExit),
            ]);
        } else {
            const [, outcome, beforeUnmount, exitFirst, settled, postExit] = fields;
            actual.push([
                name,
                outcome,
                Number(beforeUnmount),
                exitFirst === 'true',
                Number(settled),
                Number(postExit),
            ]);
        }
    }
    return [ink, actual];
}
