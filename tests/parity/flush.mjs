import { PassThrough, Writable } from 'node:stream';
import { createElement as h, useEffect, useState } from 'react';
import { render, Text, useApp, useInput, useStdout } from 'ink';

function stripAnsi(text) {
    return text.replace(/\x1b\[[0-9;?]*[A-Za-z]/g, '').trim();
}

async function runMode(mode, terminal) {
    const interactive = mode !== 'pipe';
    const hostWaits = mode !== 'app';
    const appWaits = mode !== 'host';
    const events = [];
    const pending = [];
    let bytes = '';
    let hold = false;
    const stdout = Object.assign(
        new Writable({
            write(chunk, _, done) {
                const raw = String(chunk);
                bytes += raw;
                const text = stripAnsi(raw);
                if (text) {
                    events.push('W:' + text);
                    if (hold) {
                        pending.push(() => {
                            events.push('A');
                            done();
                        });
                        return;
                    }
                    events.push('A');
                }
                done();
            },
        }),
        { isTTY: interactive, columns: 20, rows: 24 },
    );
    const stdin = Object.assign(new PassThrough(), { isTTY: true, setRawMode() {} });

    let appDone1 = Promise.resolve();
    let appDone2 = Promise.resolve();
    function Panel() {
        const [step, setStep] = useState(0);
        const [derived, setDerived] = useState(false);
        const { waitUntilRenderFlush } = useApp();
        const { write } = useStdout();
        useInput(() => setStep((n) => n + 1));
        useEffect(() => {
            events.push(`E:${step}:${derived}`);
            if (step === 1 && !derived) {
                if (!interactive) write('note\n');
                setDerived(true);
                if (appWaits) {
                    appDone1 = waitUntilRenderFlush().then(() => events.push('P1'));
                }
            } else if (step === 2 && appWaits) {
                appDone2 = waitUntilRenderFlush().then(() => events.push('P2'));
            }
        }, [step, derived, waitUntilRenderFlush, write]);
        return h(Text, null, `v${step}${derived ? '!' : ''}`);
    }

    const app = render(h(Panel), {
        stdin,
        stdout,
        interactive,
        patchConsole: false,
        maxFps: 1,
        onRender() {
            events.push('C');
        },
    });
    await app.waitUntilRenderFlush();
    events.length = 0;

    hold = true;
    stdin.write('x');
    await new Promise((resolve) => process.nextTick(resolve));
    const hostDone1 = hostWaits
        ? app.waitUntilRenderFlush().then(() => events.push('H1'))
        : Promise.resolve();
    await new Promise((resolve) => setTimeout(resolve, 25));
    events.push('BEFORE_ACK');
    hold = false;
    while (pending.length) pending.shift()();
    await Promise.all([hostDone1, appDone1]);

    if (mode === 'both') {
        await app.waitUntilRenderFlush();
        events.push('H_IDLE');
        hold = true;
        stdin.write('x');
        await new Promise((resolve) => process.nextTick(resolve));
        const hostDone2 = app.waitUntilRenderFlush().then(() => events.push('H2'));
        await new Promise((resolve) => setTimeout(resolve, 25));
        events.push('BEFORE_ACK2');
        hold = false;
        while (pending.length) pending.shift()();
        await Promise.all([hostDone2, appDone2]);
    }

    const trace = events.join(' ');
    const beforeUnmountBytes = bytes;
    app.unmount();
    await app.waitUntilExit();
    const screen = interactive
        ? (await terminal([bytes]))[0].lines
        : [beforeUnmountBytes, bytes];
    return [trace, screen];
}

export async function flush(terminal, rust) {
    const modes = ['host', 'app', 'both', 'pipe'];
    const ink = [];
    for (const mode of modes) {
        ink.push(await runMode(mode, terminal));
    }
    const raw = rust('flush').split('\x01');
    const actual = [];
    for (const [index, mode] of modes.entries()) {
        const [trace, beforeUnmount, bytes] = raw[index].split('\0');
        const screen =
            mode === 'pipe'
                ? [beforeUnmount, bytes]
                : (await terminal([bytes]))[0].lines;
        actual.push([trace, screen]);
    }
    return [ink, actual];
}
