import {PassThrough} from 'node:stream';
import {setTimeout as delay} from 'node:timers/promises';
import {createElement as h, Suspense, useState} from 'react';
import {Box, Text, render, useCursor, useInput} from 'ink';

async function waitFor(predicate) {
    for (let i = 0; i < 100 && !predicate(); i++) {
        await delay(10);
    }
}

async function runInk() {
    const stdin = Object.assign(new PassThrough(), {isTTY: true, setRawMode() {}});
    const stdout = Object.assign(new PassThrough(), {isTTY: true, columns: 20, rows: 10});
    let out = '';
    let current = '';
    stdout.on('data', data => {
        const chunk = String(data);
        out += chunk;
        current += chunk;
    });

    const abandoned = Promise.withResolvers();
    const resolvable = Promise.withResolvers();
    let resolved = false;
    let abandonedRuns = 0;
    let peerRuns = 0;

    function CursorLeaf({pos}) {
        useCursor().setCursorPosition(pos);
        return null;
    }

    function SuspendedLeaf({pos, gate, isResolved, onRun}) {
        onRun?.();
        useCursor().setCursorPosition(pos);
        if (!isResolved()) {
            throw gate.promise;
        }
        return null;
    }

    function PeerLeaf({pos}) {
        peerRuns++;
        useCursor().setCursorPosition(pos);
        return null;
    }

    function Blocker({gate}) {
        throw gate.promise;
    }

    function Scene() {
        const [stage, setStage] = useState('0');
        useInput(ch => setStage(ch));
        return h(
            Box,
            null,
            h(Text, null, 'constant'),
            stage === '0' && h(CursorLeaf, {pos: {x: 2, y: 0}}),
            stage === '1' && h(
                Box,
                null,
                h(CursorLeaf, {pos: {x: 2, y: 0}}),
                h(
                    Suspense,
                    {fallback: null},
                    h(SuspendedLeaf, {
                        pos: {x: 9, y: 0},
                        gate: abandoned,
                        isResolved: () => false,
                        onRun: () => {
                            abandonedRuns++;
                        },
                    }),
                ),
            ),
            stage === '2' && h(
                Box,
                null,
                h(CursorLeaf, {pos: {x: 2, y: 0}}),
                h(
                    Suspense,
                    {fallback: null},
                    h(PeerLeaf, {pos: {x: 8, y: 0}}),
                    h(Blocker, {gate: abandoned}),
                ),
            ),
            stage === '3' && h(
                Suspense,
                {fallback: null},
                h(SuspendedLeaf, {
                    pos: {x: 9, y: 0},
                    gate: abandoned,
                    isResolved: () => false,
                    onRun: () => {
                        abandonedRuns++;
                    },
                }),
            ),
            stage === '4' && h(CursorLeaf, {pos: {x: 5, y: 0}}),
            stage === '5' && h(CursorLeaf, {pos: undefined}),
            stage === '6' && h(
                Suspense,
                {fallback: null},
                h(SuspendedLeaf, {
                    pos: {x: 6, y: 0},
                    gate: resolvable,
                    isResolved: () => resolved,
                }),
            ),
        );
    }

    const app = render(h(Scene), {
        stdin,
        stdout,
        interactive: true,
        maxFps: 1000,
        patchConsole: false,
        kittyKeyboard: {mode: 'disabled'},
        concurrent: true,
    });
    try {
        await app.waitUntilRenderFlush();
        await waitFor(() => current.includes('\x1b[?25h'));
        await delay(10);

        for (const [ch, expectOutput] of [
            ['1', false],
            ['2', false],
            ['3', true],
            ['4', true],
            ['5', true],
            ['6', false],
        ]) {
            out += '\0';
            current = '';
            stdin.write(ch);
            if (expectOutput) {
                await waitFor(() => current.length > 0);
            }
            await delay(25);
            await app.waitUntilRenderFlush();
        }

        out += '\0';
        current = '';
        resolved = true;
        resolvable.resolve();
        await waitFor(() => current.includes('\x1b[?25h'));
        await app.waitUntilRenderFlush();

        out += '\0';
    } finally {
        app.unmount();
    }
    await app.waitUntilExit();
    if (abandonedRuns < 2 || peerRuns < 1) {
        throw new Error(`suspended renders did not run (abandoned=${abandonedRuns}, peer=${peerRuns})`);
    }
    return out;
}

async function analyze(bytes, terminal) {
    const chunks = bytes.split('\0');
    const writes = chunks.map(chunk => ({
        silent: chunk.length === 0,
        text: chunk.replace(/\x1b\[[?\d;]*[a-zA-Z]|[\r\n]/g, '').normalize('NFC'),
    }));
    return [writes, await terminal(chunks)];
}

export async function cursorCommit(terminal, rust) {
    return [
        await analyze(await runInk(), terminal),
        await analyze(rust('cursor-commit'), terminal),
    ];
}
