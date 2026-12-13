import { PassThrough } from 'node:stream';
import { createElement as h, useEffect } from 'react';
import { render, Text, useCursor } from 'ink';

const CASES = [
    { name: 'interactive-default', interactive: true },
    { name: 'pipe-default', interactive: false },
    { name: 'opt-out', interactive: true, patchConsole: false },
    { name: 'debug-interactive', interactive: true, debug: true },
    { name: 'debug-pipe', interactive: false, debug: true },
    { name: 'screen-reader', interactive: true, isScreenReaderEnabled: true },
    { name: 'alternate', interactive: true, alternateScreen: true },
];

async function runInkCase(spec) {
    const prior = [];
    const saved = {
        log: console.log,
        info: console.info,
        error: console.error,
        warn: console.warn,
    };
    console.log = (...args) => prior.push('out:' + args.join(' ') + '\n');
    console.info = (...args) => prior.push('out:' + args.join(' ') + '\n');
    console.error = (...args) => prior.push('err:' + args.join(' ') + '\n');
    console.warn = (...args) => prior.push('err:' + args.join(' ') + '\n');

    const stdout = Object.assign(new PassThrough(), { columns: 20, rows: 24, isTTY: true });
    const stderr = new PassThrough();
    const stdin = Object.assign(new PassThrough(), { isTTY: true, setRawMode() {} });
    let out = '';
    let err = '';
    stdout.on('data', (data) => {
        out += data;
    });
    stderr.on('data', (data) => {
        err += data;
    });

    const parts = [];
    const capture = () => {
        parts.push(out, err);
        out = '';
        err = '';
    };

    const cursor = !spec.isScreenReaderEnabled && !spec.debug;
    function Panel() {
        const { setCursorPosition } = useCursor();
        if (cursor) {
            setCursorPosition({ x: 1, y: 0 });
        }
        useEffect(
            () => () => {
                console.log('cleanup-out');
                console.error('cleanup-err');
            },
            [],
        );
        return h(Text, null, 'live');
    }

    try {
        console.log('before-out');
        console.error('before-err');

        const options = {
            stdin,
            stdout,
            stderr,
            interactive: spec.interactive,
            kittyKeyboard: { mode: 'disabled' },
        };
        if (spec.patchConsole !== undefined) options.patchConsole = spec.patchConsole;
        if (spec.debug !== undefined) options.debug = spec.debug;
        if (spec.isScreenReaderEnabled !== undefined) {
            options.isScreenReaderEnabled = spec.isScreenReaderEnabled;
        }
        if (spec.alternateScreen !== undefined) options.alternateScreen = spec.alternateScreen;

        const instance = render(h(Panel), options);
        await instance.waitUntilRenderFlush();
        capture();

        console.log('std-line');
        console.info('info-line');
        console.error('err-line');
        console.warn('warn-line');
        console.error('The above error occurred in <Panel>');
        await instance.waitUntilRenderFlush();
        capture();

        instance.unmount();
        await instance.waitUntilExit();
        capture();

        console.log('after-out');
        console.error('after-err');
        capture();
    } finally {
        Object.assign(console, saved);
    }

    parts.push(prior.join('\x02'));
    return parts;
}

async function normalize(spec, parts, terminal) {
    const outs = [parts[0], parts[2], parts[4], parts[6]];
    const errs = [parts[1], parts[3], parts[5], parts[7]];
    const prior = parts[8] === '' ? [] : parts[8].split('\x02');
    const syncMarkers = outs[1].match(/\x1b\[\?2026[hl]/g) ?? [];
    if (spec.interactive && !spec.debug) {
        return {
            name: spec.name,
            screen: await terminal(outs),
            errs,
            syncMarkers,
            prior,
        };
    }
    return {
        name: spec.name,
        outs,
        errs,
        syncMarkers,
        prior,
    };
}

export async function consoleRouting(terminal, rust) {
    const rustCases = rust('console').split('\x01').map((entry) => entry.split('\0'));
    const reference = [];
    const actual = [];
    for (const [index, spec] of CASES.entries()) {
        reference.push(await normalize(spec, await runInkCase(spec), terminal));
        actual.push(await normalize(spec, rustCases[index], terminal));
    }
    return [reference, actual];
}
