import {createElement as h} from 'react';
import {Text, useCursor} from 'ink';

function Reading({message, x}) {
    useCursor().setCursorPosition({x, y: 0});
    return h(Text, null, message);
}

export async function readerLive(observe, rust) {
    const first = 'one two 界abc quick shift';
    const panel = (message, x) => h(Reading, {message, x});
    const options = {interactive: true, isScreenReaderEnabled: true, maxFps: 1};
    const chunks = [];
    await observe(panel(first, 0), options, (state, app) => {
        const capture = () => {
            chunks.push(state.out);
            state.out = '';
        };
        capture();
        for (const [message, x] of [[first, 0], [first, 1], ['go 1', 2], ['go 2', 3], ['abcdefghi 界a', 4]]) {
            app.rerender(panel(message, x));
            capture();
        }
        for (const [columns, rows] of [[6, 24], [12, 24], [16, 24], [20, 24], [20, 8]]) {
            Object.assign(state.stdout, {columns, rows});
            state.stdout.emit('resize');
            capture();
        }
        for (const [message, x] of [['', 5], ['', 5], ['a\tb\nend', 6]]) {
            app.rerender(panel(message, x));
            capture();
        }
    });
    // Synchronization markers can frame an otherwise silent commit.
    return [chunks.join('\0'), rust('reader-live')].map(bytes => bytes.replaceAll(/\x1b\[\?2026[hl]/g, ''));
}
