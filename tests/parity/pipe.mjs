import { spawn } from 'node:child_process';
import { PassThrough } from 'node:stream';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { createElement as h, useEffect, useState } from 'react';
import { Box, render, Static, Text, useAnimation, useApp, useCursor } from 'ink';

function makePipeStreams() {
    const stdout = Object.assign(new PassThrough(), { columns: 40, rows: 4, isTTY: false });
    const stdin = Object.assign(new PassThrough(), { isTTY: false });
    const stderr = new PassThrough();
    let out = '';
    stdout.on('data', (chunk) => {
        out += String(chunk);
    });
    return {
        stdout,
        stdin,
        stderr,
        take() {
            const current = out;
            out = '';
            return current;
        },
    };
}

function drivenOptions(streams) {
    return {
        stdin: streams.stdin,
        stdout: streams.stdout,
        stderr: streams.stderr,
        interactive: false,
        alternateScreen: true,
        patchConsole: false,
        maxFps: 1000,
        kittyKeyboard: { mode: 'enabled' },
    };
}

async function drivenBatches() {
    function Scene({ step }) {
        useCursor().setCursorPosition({ x: 2, y: 0 });
        const items = step <= 2 ? ['b0'] : ['b0', 'b1'];
        const live =
            step === 0
                ? ['live-0']
                : step === 1
                  ? ['live-1']
                  : step === 2
                    ? ['live-2']
                    : step === 3
                      ? ['live-3']
                      : ['final', 'second'];
        return h(
            Box,
            { flexDirection: 'column' },
            h(Static, { items }, (item, i) => h(Text, { key: i }, item)),
            ...live.map((line, i) => h(Text, { key: i }, line)),
        );
    }

    const streams = makePipeStreams();
    const inst = render(h(Scene, { step: 0 }), drivenOptions(streams));
    await inst.waitUntilRenderFlush();
    const steps = [streams.take()];
    for (let step = 1; step <= 4; step++) {
        inst.rerender(h(Scene, { step }));
        await inst.waitUntilRenderFlush();
        if (step === 4) inst.clear();
        steps.push(streams.take());
    }
    inst.unmount();
    await inst.waitUntilExit();
    steps.push(streams.take());
    return steps;
}

async function drivenMount(element) {
    const streams = makePipeStreams();
    const inst = render(element, drivenOptions(streams));
    await inst.waitUntilRenderFlush();
    const before = streams.take();
    inst.unmount();
    await inst.waitUntilExit();
    const after = streams.take();
    return [before, after];
}

function StaticOnly() {
    useCursor().setCursorPosition({ x: 0, y: 0 });
    return h(Static, { items: ['s0', 's1'] }, (item, i) => h(Text, { key: i }, item));
}

function Fullscreen() {
    useCursor().setCursorPosition({ x: 1, y: 2 });
    return h(
        Box,
        { flexDirection: 'column' },
        ...Array.from({ length: 6 }, (_, row) => h(Text, { key: row }, 'row-' + row)),
    );
}

function runPipedChild(command, args, expectEarlyPrefix) {
    return new Promise((resolve, reject) => {
        const child = spawn(command, args, {
            stdio: ['pipe', 'pipe', 'pipe'],
            env: { ...process.env, FORCE_COLOR: '0' },
        });
        const chunks = [];
        let stderr = '';
        let earlySeen = false;
        const timer = setTimeout(() => {
            child.kill('SIGKILL');
            reject(new Error(`timed out: ${command} ${args.join(' ')}`));
        }, 10000);
        child.stdout.on('data', (data) => {
            const text = String(data);
            chunks.push(text);
            if (expectEarlyPrefix && !earlySeen) {
                const soFar = chunks.join('');
                if (soFar.startsWith(expectEarlyPrefix) && !soFar.includes('done') && !soFar.includes('frame=2')) {
                    earlySeen = true;
                }
            }
        });
        child.stderr.on('data', (data) => {
            stderr += String(data);
        });
        child.on('error', (error) => {
            clearTimeout(timer);
            reject(error);
        });
        child.on('close', (code) => {
            clearTimeout(timer);
            if (code !== 0 || stderr !== '') {
                reject(new Error(`${command} ${args.join(' ')} failed: code=${code} err=${stderr}`));
                return;
            }
            const output = chunks.join('');
            resolve({
                output,
                early: expectEarlyPrefix ? earlySeen : null,
                controls: output.includes('\x1b') || output.includes('\r'),
            });
        });
    });
}

export async function pipe(binary, rust) {
    const self = fileURLToPath(import.meta.url);
    const inkDriven = [
        await drivenBatches(),
        await drivenMount(h(StaticOnly)),
        await drivenMount(null),
        await drivenMount(h(Fullscreen)),
    ];
    const rustDriven = rust('pipe')
        .split('\0')
        .map((record) => record.split('\x1f'));

    const subCases = [
        ['sub-idle', null],
        ['sub-empty', null],
        ['sub-async-idle', 'b0\n'],
        ['sub-explicit-exit', 'e0\n'],
    ];
    const inkSub = [];
    const rustSub = [];
    for (const [mode, earlyPrefix] of subCases) {
        inkSub.push(await runPipedChild(process.execPath, [self, mode], earlyPrefix));
        rustSub.push(await runPipedChild(binary, ['pipe', mode], earlyPrefix));
    }

    return [
        { driven: inkDriven, sub: inkSub },
        { driven: rustDriven, sub: rustSub },
    ];
}

async function childAsyncIdle() {
    function AsyncIdle() {
        const [items, setItems] = useState(['b0']);
        const [phase, setPhase] = useState('working-0');
        useCursor().setCursorPosition({ x: 1, y: 0 });
        useEffect(() => {
            const t1 = setTimeout(() => {
                setItems(['b0', 'b1']);
                setPhase('working-1');
            }, 60);
            const t2 = setTimeout(() => {
                setItems(['b0', 'b1', 'b2']);
                setPhase('done');
            }, 120);
            return () => {
                clearTimeout(t1);
                clearTimeout(t2);
            };
        }, []);
        return h(
            Box,
            { flexDirection: 'column' },
            h(Static, { items }, (item, i) => h(Text, { key: i }, item)),
            h(Text, null, phase),
        );
    }
    const inst = render(h(AsyncIdle), { patchConsole: false });
    await inst.waitUntilExit();
}

async function childExplicitExit() {
    function ExplicitExit() {
        const { frame } = useAnimation({ interval: 45, isActive: true });
        const { exit } = useApp();
        const [items, setItems] = useState(['e0']);
        const [step, setStep] = useState(0);
        const [lastFrame, setLastFrame] = useState(0);
        useCursor().setCursorPosition({ x: 0, y: 0 });
        useEffect(() => {
            if (frame > lastFrame) {
                setLastFrame(frame);
                if (step === 0) {
                    setStep(1);
                    setItems(['e0', 'e1']);
                } else if (step === 1) {
                    setStep(2);
                }
            }
        }, [frame, lastFrame, step]);
        useEffect(() => {
            if (step === 2) {
                exit();
            }
        }, [step, exit]);
        return h(
            Box,
            { flexDirection: 'column' },
            h(Static, { items }, (item, i) => h(Text, { key: i }, item)),
            h(Text, null, 'frame=' + step),
        );
    }
    const inst = render(h(ExplicitExit), { patchConsole: false, maxFps: 1000 });
    await inst.waitUntilExit();
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
    const mode = process.argv[2];
    if (mode === 'sub-idle') {
        function Idle() {
            useCursor().setCursorPosition({ x: 1, y: 0 });
            return h(Text, null, 'idle-only');
        }
        const inst = render(h(Idle), { patchConsole: false });
        await inst.waitUntilExit();
    } else if (mode === 'sub-empty') {
        const inst = render(null, { patchConsole: false });
        await inst.waitUntilExit();
    } else if (mode === 'sub-async-idle') {
        await childAsyncIdle();
    } else if (mode === 'sub-explicit-exit') {
        await childExplicitExit();
    }
}
