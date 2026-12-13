import {PassThrough} from 'node:stream';
import {createElement as h} from 'react';
import {Box, Static, Text, render, useCursor} from 'ink';
import xterm from '@xterm/headless';

function View({staticKey = '', items = [], lines = [], cursor}) {
    const {setCursorPosition} = useCursor();
    setCursorPosition(cursor);
    return h(
        Box,
        {flexDirection: 'column'},
        staticKey
            ? h(Static, {key: staticKey, items}, (item, i) => h(Text, {key: i}, item))
            : null,
        ...lines.map((line, i) => h(Text, {key: i}, line)),
    );
}

async function runInkScenario({rows, alternateScreen = false, incremental = false}, initial, steps) {
    const stdin = Object.assign(new PassThrough(), {isTTY: true, setRawMode() {}});
    const stdout = Object.assign(new PassThrough(), {isTTY: true, columns: 20, rows});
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
        interactive: true,
        alternateScreen,
        incrementalRendering: incremental,
        patchConsole: false,
        kittyKeyboard: {mode: 'disabled'},
        maxFps: 1000,
    });
    try {
        await app.waitUntilRenderFlush();
        mark();
        for (const step of steps) {
            if (step.type === 'update') {
                app.rerender(h(View, step.props));
                await app.waitUntilRenderFlush();
            } else if (step.type === 'resize') {
                stdout.columns = step.columns;
                stdout.rows = step.rows;
                stdout.emit('resize');
                await app.waitUntilRenderFlush();
            } else if (step.type === 'clear') {
                app.clear();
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

async function evaluate(raw, {rows, prefix = '', resizes = {}}) {
    if (/\x1b\[[23]J/.test(raw)) {
        throw new Error(`unexpected CSI 2J/3J clear in ${JSON.stringify(raw)}`);
    }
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
    const chunks = raw.split('\0');
    for (const [index, chunk] of chunks.entries()) {
        if (resizes[index]) {
            term.resize(...resizes[index]);
        }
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
    return states;
}

const scenarios = [
    {
        name: 'inline-standard',
        config: {rows: 5, prefix: 'hist0\nhist1\n'},
        initial: {staticKey: 'a', items: ['st0'], lines: ['a0', 'a1']},
        steps: [
            {type: 'update', props: {staticKey: 'a', items: ['st0', 'st1'], lines: ['e0', 'e1', 'e2', 'e3', 'e4']}},
            {type: 'update', props: {staticKey: 'a', items: ['st0', 'st1'], lines: ['u0', 'u1', 'u2', 'u3', 'u4']}},
            {type: 'update', props: {staticKey: 'a', items: ['st0', 'st1'], lines: ['o0', 'o1', 'o2', 'o3', 'o4', 'o5', 'o6']}},
            {type: 'update', props: {staticKey: 'a', items: ['st0', 'st1'], lines: ['s0', 's1']}},
        ],
    },
    {
        name: 'inline-incremental',
        config: {rows: 4, incremental: true, prefix: 'hist0\n'},
        initial: {lines: ['a0', 'a1', 'a2', 'a3'], cursor: {x: 2, y: 1}},
        steps: [
            {type: 'update', props: {lines: ['a0', 'a1*', 'a2', 'a3'], cursor: {x: 2, y: 1}}},
            {type: 'update', props: {lines: ['a0', 'a1*', 'a2', 'a3', 'a4', 'a5']}},
            {type: 'update', props: {lines: ['s0', 's1'], cursor: {x: 1, y: 0}}},
            {type: 'update', props: {lines: ['f0', 'f1', 'f2', 'f3'], cursor: {x: 1, y: 2}}},
        ],
    },
    {
        name: 'inline-resize-cursor',
        config: {rows: 6, prefix: 'hist0\n', resizes: {1: [20, 3], 2: [20, 5]}},
        initial: {lines: ['r0', 'r1', 'r2', 'r3'], cursor: {x: 1, y: 1}},
        steps: [
            {type: 'resize', columns: 20, rows: 3},
            {type: 'resize', columns: 20, rows: 5},
        ],
    },
    {
        name: 'inline-resize-nocursor',
        config: {rows: 6, prefix: 'hist0\n', resizes: {1: [20, 4], 2: [20, 3]}},
        initial: {lines: ['r0', 'r1', 'r2', 'r3']},
        steps: [
            {type: 'resize', columns: 20, rows: 4},
            {type: 'resize', columns: 20, rows: 3},
        ],
    },
    {
        name: 'alternate-replay',
        config: {
            rows: 5,
            alternateScreen: true,
            prefix: 'hist0\nhist1\n',
            resizes: {5: [20, 4], 6: [20, 6]},
        },
        initial: {staticKey: 'a', items: ['st0'], lines: ['a0', 'a1'], cursor: {x: 1, y: 0}},
        steps: [
            {type: 'update', props: {staticKey: 'a', items: ['st0', 'st1'], lines: ['e0', 'e1', 'e2', 'e3', 'e4'], cursor: {x: 2, y: 1}}},
            {type: 'update', props: {staticKey: 'a', items: ['st0', 'st1'], lines: ['o0', 'o1', 'o2', 'o3', 'o4', 'o5']}},
            {type: 'update', props: {staticKey: 'a', items: ['st0', 'st1'], lines: ['s0', 's1']}},
            {type: 'update', props: {staticKey: 'a', items: ['st0', 'st1'], lines: ['r0', 'r1', 'r2', 'r3']}},
            {type: 'resize', columns: 20, rows: 4},
            {type: 'resize', columns: 20, rows: 6},
        ],
    },
    {
        name: 'alternate-static-reset',
        config: {rows: 4, alternateScreen: true},
        initial: {staticKey: 'a', items: ['old0'], lines: ['a0']},
        steps: [
            {type: 'update', props: {staticKey: 'b', items: ['new0'], lines: ['e0', 'e1', 'e2', 'e3']}},
            {type: 'update', props: {staticKey: 'b', items: ['new0'], lines: ['s0']}},
        ],
    },
    {
        name: 'inline-clear-fullscreen',
        config: {rows: 4, prefix: 'hist0\n'},
        initial: {lines: ['c0', 'c1', 'c2', 'c3']},
        steps: [{type: 'clear'}],
    },
];

export async function viewport(rust) {
    const rustRuns = rust('viewport').split('\x01');
    if (rustRuns.length !== scenarios.length) {
        throw new Error(`expected ${scenarios.length} viewport runs, got ${rustRuns.length}`);
    }
    const expected = [];
    const actual = [];
    for (const [index, scenario] of scenarios.entries()) {
        const inkRaw = await runInkScenario(scenario.config, scenario.initial, scenario.steps);
        expected.push([scenario.name, await evaluate(inkRaw, scenario.config)]);
        actual.push([scenario.name, await evaluate(rustRuns[index], scenario.config)]);
    }
    return [expected, actual];
}
