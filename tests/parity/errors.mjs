import { PassThrough } from 'node:stream';
import { pathToFileURL } from 'node:url';
import { Component, createElement as h, useEffect, useState } from 'react';
import { Box, Text, render, useInput } from 'ink';

function clockError(message) {
    const url = pathToFileURL(process.cwd() + '/clock.txt').href;
    const err = new Error(message);
    err.stack = `Error: ${message}\n    at Failing (${url}:5:7)\n    at Parent (${url}:4:1)`;
    return err;
}

class UserBoundary extends Component {
    state = { error: null };

    static getDerivedStateFromError(error) {
        return { error };
    }

    componentDidCatch(_error, info) {
        const names = (info?.componentStack ?? '')
            .split('\n')
            .map((line) => line.trim().match(/^at\s+([A-Za-z0-9_]+)/)?.[1])
            .filter(Boolean)
            .slice(0, 2);
        this.props.onContext(names.join('>'));
    }

    render() {
        if (this.state.error) {
            return h(Text, null, `caught:${this.state.error.message}`);
        }
        return this.props.children;
    }
}

function CaughtFailing({ fail }) {
    if (fail) throw clockError('caught boom');
    return h(Text, null, 'ok');
}

function CaughtParent({ fail }) {
    return h(CaughtFailing, { fail });
}

function CaughtScene({ failOnMount, events, onContext }) {
    const [fail, setFail] = useState(failOnMount);
    useInput(() => setFail(true));
    useEffect(() => () => events.push('cleanup'), []);
    return h(UserBoundary, { onContext }, h(CaughtParent, { fail }));
}

function MountFailing() {
    throw clockError('mount boom');
}

function MountParent({ events }) {
    useEffect(() => () => events.push('parent-cleanup'), []);
    return h(MountFailing);
}

function UpdateSibling({ events }) {
    useEffect(() => () => events.push('sibling-cleanup'), []);
    return h(Text, null, 'alive');
}

function UpdateFailing({ fail }) {
    if (fail) throw clockError('update boom');
    return h(Text, null, 'ready');
}

function UpdateParent({ events }) {
    const [fail, setFail] = useState(false);
    useInput(() => setFail(true));
    useEffect(() => () => events.push('parent-cleanup'), []);
    return h(Box, { flexDirection: 'column' }, h(UpdateSibling, { events }), h(UpdateFailing, { fail }));
}

function VariantScene({ kind }) {
    if (kind === 'unparsed') {
        const err = new Error('native err');
        err.stack = 'Error: native err\n    at native\n    at Failing (missing.js:9:4)';
        throw err;
    }
    if (kind === 'bare') {
        const err = new Error('bare');
        err.stack = undefined;
        throw err;
    }
    if (kind === 'multiline') {
        const err = new Error('line1\nline2');
        err.stack = 'Error: line1\nline2\n    at Multi (missing.js:3:2)';
        throw err;
    }
    throw clockError('boom');
}

async function runSession(element, options, drive) {
    const stdin = Object.assign(new PassThrough(), {
        isTTY: true,
        setRawMode() {},
    });
    const stdout = Object.assign(new PassThrough(), {
        columns: 60,
        rows: 24,
        isTTY: options.interactive,
    });
    const stderr = new PassThrough();
    let out = '';
    stdout.on('data', (chunk) => {
        out += chunk;
    });
    const inst = render(element, {
        stdin,
        stdout,
        stderr,
        patchConsole: false,
        kittyKeyboard: { mode: 'disabled' },
        ...options,
    });
    if (drive) {
        await drive(stdin, inst);
    }
    let exit;
    try {
        await inst.waitUntilExit();
        exit = 'ok';
    } catch (error) {
        exit = 'err:' + error.message;
    }
    return { out, exit };
}

function normalizeEvents(eventsRaw, kind) {
    const events = eventsRaw ? eventsRaw.split(',').filter(Boolean) : [];
    const settledIndex = events.findIndex((e) => e.startsWith('settled:'));
    if (settledIndex === -1) return events;
    const before = events.slice(0, settledIndex);
    const settled = events.slice(settledIndex);
    // React skips useEffect cleanup on an uncommitted mount, whereas Dioxus drops partially constructed scopes.
    if (kind === 'mount') {
        return settled;
    }
    // React tears down effects top-down while Rust Drop runs bottom-up; both must finish all cleanups before settlement.
    return [...before.sort(), ...settled];
}

async function summarize(terminal, record, { debug, interactive, reader, kind }) {
    const [out, exit, context, eventsRaw] = record;
    const events = normalizeEvents(eventsRaw, kind);
    const cursorRestored = interactive ? out.includes('\x1b[?25h') : !out.includes('\x1b[?25h');
    const errorCount = (out.match(/ ERROR /g) ?? []).length;
    if (reader) {
        return { spoken: out, exit, events };
    }
    if (debug) {
        const snapshots = out
            .replace(/\x1b\[\?25h/g, '')
            .replace(/\n$/, '');
        const screen = await terminal([snapshots], 60);
        return {
            lines: screen[0].lines,
            errorCount,
            cursorRestored,
            trailingNewline: !interactive ? out.endsWith('\n') : true,
            context,
            exit,
            events,
        };
    }
    const screen = await terminal([out], 60);
    return {
        lines: screen[0].lines,
        errorCount,
        cursorRestored,
        context,
        exit,
        events,
    };
}

export async function errors(terminal, rust) {
    const rustRecords = rust('errors')
        .split('\0')
        .map((entry) => entry.split('\x01'));
    const inkSummaries = [];
    const rustSummaries = [];

    const push = async (inkRec, meta) => {
        const rustRec = rustRecords.shift();
        inkSummaries.push(await summarize(terminal, inkRec, meta));
        rustSummaries.push(await summarize(terminal, rustRec, meta));
    };

    for (const failOnMount of [true, false]) {
        for (const debug of [false, true]) {
            for (const interactive of [false, true]) {
                const events = [];
                let context = '';
                const { out, exit } = await runSession(
                    h(CaughtScene, { failOnMount, events, onContext: (c) => (context = c) }),
                    { debug, interactive },
                    async (stdin, inst) => {
                        await inst.waitUntilRenderFlush();
                        if (!failOnMount) {
                            stdin.write('x');
                            await inst.waitUntilRenderFlush();
                        }
                        inst.unmount();
                    }
                );
                events.push(`settled:${exit}`);
                await push([out, exit, context, events.join(',')], {
                    debug,
                    interactive,
                    reader: false,
                    kind: 'caught',
                });
            }
        }
    }

    for (const debug of [false, true]) {
        for (const interactive of [false, true]) {
            const events = [];
            const { out, exit } = await runSession(
                h(MountParent, { events }),
                { debug, interactive }
            );
            events.push(`settled:${exit}`);
            await push([out, exit, '', events.join(',')], {
                debug,
                interactive,
                reader: false,
                kind: 'mount',
            });
        }
    }

    for (const debug of [false, true]) {
        for (const interactive of [false, true]) {
            const events = [];
            const { out, exit } = await runSession(
                h(UpdateParent, { events }),
                { debug, interactive },
                async (stdin, inst) => {
                    await inst.waitUntilRenderFlush();
                    stdin.write('x');
                }
            );
            events.push(`settled:${exit}`);
            await push([out, exit, '', events.join(',')], {
                debug,
                interactive,
                reader: false,
                kind: 'update',
            });
        }
    }

    for (const kind of ['unparsed', 'bare', 'multiline', 'reader']) {
        const reader = kind === 'reader';
        const { out, exit } = await runSession(
            h(VariantScene, { kind }),
            { debug: false, interactive: false, isScreenReaderEnabled: reader }
        );
        await push([out, exit, '', ''], {
            debug: false,
            interactive: false,
            reader,
            kind: 'variant',
        });
    }

    if (rustRecords.length !== 0) {
        throw new Error(`unexpected trailing rust error records: ${rustRecords.length}`);
    }
    return [inkSummaries, rustSummaries];
}
