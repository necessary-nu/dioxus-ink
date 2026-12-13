import {PassThrough} from 'node:stream';
import {createElement as h} from 'react';
import {Box, Static, Text, render, useCursor, useStdout} from 'ink';
import xterm from '@xterm/headless';

async function runInkScenario(config, initial, steps) {
    let stdoutHandle;
    function Cursor({pos}) {
        const {setCursorPosition} = useCursor();
        setCursorPosition(pos);
        return null;
    }

    function View({items = [], lines = [], cursor}) {
        stdoutHandle = useStdout();
        return h(
            Box,
            {flexDirection: 'column'},
            cursor ? h(Cursor, {pos: cursor}) : null,
            items.length
                ? h(Static, {key: 'st', items}, (item, i) => h(Text, {key: i}, item))
                : null,
            ...lines.map((line, i) => h(Text, {key: i}, line)),
        );
    }

    const stdin = Object.assign(new PassThrough(), {isTTY: true, setRawMode() {}});
    const stdout = Object.assign(new PassThrough(), {
        isTTY: config.isTTY ?? true,
        columns: 20,
        rows: config.rows ?? 5,
    });
    const chunks = [];
    let current = '';
    stdout.on('data', data => {
        current += String(data);
    });
    const mark = () => {
        chunks.push(current);
        current = '';
    };
    const app = render(h(View, initial), {
        stdin,
        stdout,
        interactive: config.interactive ?? true,
        debug: config.debug ?? false,
        alternateScreen: config.alternateScreen ?? false,
        incrementalRendering: config.incremental ?? false,
        isScreenReaderEnabled: config.screenReader ?? false,
        patchConsole: false,
        kittyKeyboard: {mode: 'disabled'},
        maxFps: config.maxFps ?? 1000,
    });
    try {
        await app.waitUntilRenderFlush();
        mark();
        for (const step of steps) {
            if (step.type === 'clear') {
                app.clear();
            } else if (step.type === 'rerender') {
                app.rerender(h(View, step.props));
                if (step.flush !== false) {
                    await app.waitUntilRenderFlush();
                }
            } else if (step.type === 'write') {
                stdoutHandle.write(step.data);
            }
            mark();
        }
    } finally {
        app.unmount();
    }
    await app.waitUntilExit();
    mark();
    return chunks.join('\0');
}

async function evaluateTerminal(raw, {rows = 5, prefix = '', clear2Index}) {
    const chunks = raw.split('\0');
    const term = new xterm.Terminal({
        cols: 20,
        rows,
        allowProposedApi: true,
        convertEol: true,
    });
    const states = [];
    let visible = true;
    if (prefix) {
        await new Promise(resolve => term.write(prefix, resolve));
    }
    for (const chunk of chunks) {
        await new Promise(resolve => term.write(chunk, resolve));
        for (const match of chunk.matchAll(/\x1b\[\?25([lh])/g)) {
            visible = match[1] === 'h';
        }
        const screen = term.buffer.active;
        const lines = [];
        for (let y = 0; y < screen.length; y++) {
            lines.push(screen.getLine(y).translateToString(true));
        }
        states.push({
            buffer: screen.type,
            scrollback: lines.slice(0, screen.baseY),
            viewport: lines.slice(screen.baseY, screen.baseY + term.rows),
            cursor: [screen.cursorX, screen.cursorY, visible],
        });
    }
    term.dispose();
    return {
        secondClearSilent: chunks[clear2Index] === '',
        states,
    };
}

const scenarios = [
    {
        name: 'pipe-unmount',
        raw: true,
        config: {interactive: false, isTTY: false, rows: 5},
        initial: {items: ['st0'], lines: ['a0', 'a1']},
        steps: [{type: 'clear'}, {type: 'clear'}],
    },
    {
        name: 'pipe-rerender',
        raw: true,
        config: {interactive: false, isTTY: false, rows: 5},
        initial: {items: ['st0'], lines: ['a0', 'a1']},
        steps: [
            {type: 'clear'},
            {type: 'clear'},
            {type: 'rerender', props: {items: ['st0'], lines: ['b0']}},
        ],
    },
    {
        name: 'debug-pipe',
        raw: true,
        config: {interactive: false, debug: true, rows: 5},
        initial: {items: ['st0'], lines: ['a0', 'a1']},
        steps: [
            {type: 'clear'},
            {type: 'clear'},
            {type: 'write', data: 'msg\n'},
        ],
    },
    {
        name: 'debug-tty',
        raw: true,
        config: {interactive: true, debug: true, rows: 5},
        initial: {items: ['st0'], lines: ['a0', 'a1']},
        steps: [
            {type: 'clear'},
            {type: 'clear'},
            {type: 'rerender', props: {items: ['st0'], lines: ['b0']}},
        ],
    },
    {
        name: 'inline-unmount',
        config: {rows: 6, prefix: 'hist0\nhist1\n', clear2Index: 2},
        initial: {items: ['st0'], lines: ['a0', 'a1'], cursor: {x: 1, y: 0}},
        steps: [{type: 'clear'}, {type: 'clear'}],
    },
    {
        name: 'inline-rerender-same',
        config: {rows: 6, prefix: 'hist0\n', clear2Index: 2},
        initial: {items: ['st0'], lines: ['a0', 'a1'], cursor: {x: 1, y: 0}},
        steps: [
            {type: 'clear'},
            {type: 'clear'},
            {type: 'rerender', props: {items: ['st0'], lines: ['a0', 'a1'], cursor: {x: 1, y: 0}}},
        ],
    },
    {
        name: 'inline-rerender-new',
        config: {rows: 6, prefix: 'hist0\n', clear2Index: 2},
        initial: {items: ['st0'], lines: ['a0', 'a1'], cursor: {x: 1, y: 0}},
        steps: [
            {type: 'clear'},
            {type: 'clear'},
            {type: 'rerender', props: {items: ['st0'], lines: ['b0'], cursor: {x: 0, y: 0}}},
        ],
    },
    {
        name: 'incremental-unmount',
        config: {rows: 6, incremental: true, prefix: 'hist0\n', clear2Index: 2},
        initial: {lines: ['a0', 'a1'], cursor: {x: 1, y: 0}},
        steps: [{type: 'clear'}, {type: 'clear'}],
    },
    {
        name: 'incremental-rerender-same',
        config: {rows: 6, incremental: true, prefix: 'hist0\n', clear2Index: 2},
        initial: {lines: ['a0', 'a1'], cursor: {x: 1, y: 0}},
        steps: [
            {type: 'clear'},
            {type: 'clear'},
            {type: 'rerender', props: {lines: ['a0', 'a1'], cursor: {x: 1, y: 0}}},
        ],
    },
    {
        name: 'fullscreen-unmount',
        config: {rows: 4, prefix: 'hist0\n', clear2Index: 2},
        initial: {lines: ['f0', 'f1', 'f2', 'f3']},
        steps: [{type: 'clear'}, {type: 'clear'}],
    },
    {
        name: 'fullscreen-rerender-same',
        config: {rows: 4, prefix: 'hist0\n', clear2Index: 2},
        initial: {lines: ['f0', 'f1', 'f2', 'f3']},
        steps: [
            {type: 'clear'},
            {type: 'clear'},
            {type: 'rerender', props: {lines: ['f0', 'f1', 'f2', 'f3']}},
        ],
    },
    {
        name: 'alternate-unmount',
        config: {rows: 5, alternateScreen: true, prefix: 'hist0\nhist1\n', clear2Index: 2},
        initial: {items: ['st0'], lines: ['a0', 'a1']},
        steps: [{type: 'clear'}, {type: 'clear'}],
    },
    {
        name: 'alternate-rerender',
        config: {rows: 5, alternateScreen: true, prefix: 'hist0\nhist1\n', clear2Index: 2},
        initial: {items: ['st0'], lines: ['a0', 'a1']},
        steps: [
            {type: 'clear'},
            {type: 'clear'},
            {type: 'rerender', props: {items: ['st0'], lines: ['b0']}},
        ],
    },
    {
        name: 'reader-unmount',
        config: {rows: 5, screenReader: true, prefix: 'hist0\n', clear2Index: 2},
        initial: {items: ['st0'], lines: ['spoken']},
        steps: [{type: 'clear'}, {type: 'clear'}],
    },
    {
        name: 'reader-rerender-same',
        config: {rows: 5, screenReader: true, prefix: 'hist0\n', clear2Index: 2},
        initial: {items: ['st0'], lines: ['spoken']},
        steps: [
            {type: 'clear'},
            {type: 'clear'},
            {type: 'rerender', props: {items: ['st0'], lines: ['spoken']}},
        ],
    },
    {
        name: 'nontty-interactive-unmount',
        config: {rows: 5, isTTY: false, prefix: 'hist0\n', clear2Index: 2},
        initial: {lines: ['a0', 'a1']},
        steps: [{type: 'clear'}, {type: 'clear'}],
    },
    {
        name: 'throttled-same-unmount',
        config: {rows: 5, maxFps: 1, prefix: 'hist0\n', clear2Index: 3},
        initial: {lines: ['steady']},
        steps: [
            {type: 'rerender', props: {lines: ['steady']}, flush: false},
            {type: 'clear'},
            {type: 'clear'},
        ],
    },
    {
        name: 'throttled-diff-unmount',
        config: {rows: 5, maxFps: 1, prefix: 'hist0\n', clear2Index: 3},
        initial: {lines: ['steady']},
        steps: [
            {type: 'rerender', props: {lines: ['changed']}, flush: false},
            {type: 'clear'},
            {type: 'clear'},
        ],
    },
];

export async function clear(rust) {
    const rustRuns = rust('clear').split('\x01');
    if (rustRuns.length !== scenarios.length) {
        throw new Error(`expected ${scenarios.length} clear runs, got ${rustRuns.length}`);
    }
    const expected = [];
    const actual = [];
    for (const [index, scenario] of scenarios.entries()) {
        const inkRaw = await runInkScenario(scenario.config, scenario.initial, scenario.steps);
        const rustRaw = rustRuns[index];
        if (scenario.raw) {
            expected.push([scenario.name, inkRaw.split('\0')]);
            actual.push([scenario.name, rustRaw.split('\0')]);
        } else {
            expected.push([scenario.name, await evaluateTerminal(inkRaw, scenario.config)]);
            actual.push([scenario.name, await evaluateTerminal(rustRaw, scenario.config)]);
        }
    }
    return [expected, actual];
}
