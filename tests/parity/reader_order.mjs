import { PassThrough } from 'node:stream';
import { createElement as h, Fragment } from 'react';
import { Box, Spacer, Static, Text } from 'ink';

const ITEMS = ['a', 'ab', 'ab', 'abc', 'abc', 'abcd', 'abcde'];

function orderTree() {
    return h(
        Fragment,
        null,
        h(
            Box,
            { flexDirection: 'row' },
            h(Text, null, 'r1'),
            h(Spacer),
            h(Text, null, ''),
            h(Box, { display: 'none' }, h(Text, null, 'skip')),
            h(Box, { 'aria-hidden': true }, h(Text, null, 'aria')),
            h(Text, null, 'r2'),
            h(Text, null, 'r3'),
        ),
        h(
            Box,
            { flexDirection: 'row-reverse' },
            h(Text, null, 'first'),
            h(
                Box,
                { flexDirection: 'column-reverse' },
                h(Text, null, 'c1'),
                h(Box, { display: 'none' }, h(Text, null, 'hidden')),
                h(Text, null, 'c2'),
            ),
            h(Text, null, 'last'),
        ),
        h(
            Box,
            { flexDirection: 'column' },
            h(Text, null, 'k1'),
            h(Box, { display: 'none' }, h(Box, { display: 'flex' }, h(Text, null, 'nested'))),
            h(Box, { 'aria-hidden': true }, h(Text, null, 'gone')),
            h(Text, null, 'k2'),
        ),
        h(
            Box,
            { flexDirection: 'column-reverse' },
            h(Text, null, 'bottom'),
            h(Box, { flexDirection: 'row' }, h(Text, null, 'x'), h(Text, null, 'y')),
            h(Text, null, 'top'),
        ),
        h(Text, null, 'tail'),
    );
}

function staticDirectionScene(flexDirection) {
    return h(
        Fragment,
        null,
        h(Static, { items: ['one', 'two'], style: { flexDirection } }, (item, i) =>
            h(Text, { key: i }, item),
        ),
        h(Text, null, 'live'),
    );
}

function toggledFrame(mode, step) {
    const hidden = step === 1 || step === 5;
    const items = [...ITEMS[step]];
    const tail = step >= 2 && step <= 4 ? 'stay' : String(step);
    const style = mode === 'self-display' ? { display: hidden ? 'none' : 'flex' } : undefined;
    const history = h(Static, { items, style }, (ch) => h(Text, { key: ch }, ch));
    return h(
        Fragment,
        null,
        h(
            Box,
            {
                display: hidden && mode === 'ancestor-display' ? 'none' : 'flex',
                'aria-hidden': hidden && mode === 'ancestor-aria',
            },
            history,
        ),
        h(
            Box,
            { flexDirection: 'row' },
            h(Text, null, 'lead'),
            h(Box, { display: hidden ? 'none' : 'flex' }, h(Text, null, 'mid')),
            h(Text, null, tail),
        ),
    );
}

function interactiveOptions() {
    const stdout = Object.assign(new PassThrough(), { columns: 40, rows: 24, isTTY: false });
    return {
        stdout,
        interactive: true,
        isScreenReaderEnabled: true,
    };
}

async function captureSteps(observe, frames) {
    const options = interactiveOptions();
    const chunks = [];
    let out = '';
    options.stdout.on('data', (data) => {
        out += data;
    });
    const capture = () => {
        chunks.push(out);
        out = '';
    };
    await observe(frames[0], options, async (_, app) => {
        await app.waitUntilRenderFlush();
        capture();
        for (let i = 1; i < frames.length; i++) {
            app.rerender(frames[i]);
            await app.waitUntilRenderFlush();
            capture();
        }
    });
    capture();
    return chunks.join('\x1f');
}

export async function readerOrder(observe, rust) {
    const samples = [];
    const pipe = await observe(orderTree(), { isScreenReaderEnabled: true });
    samples.push(pipe.out);
    for (const direction of ['column', 'column-reverse', 'row', 'row-reverse']) {
        samples.push(await captureSteps(observe, [staticDirectionScene(direction)]));
    }
    for (const mode of ['ancestor-display', 'ancestor-aria', 'self-display']) {
        const frames = ITEMS.map((_, step) => toggledFrame(mode, step));
        samples.push(await captureSteps(observe, frames));
    }
    return [samples.join('\0'), rust('reader-order')];
}
