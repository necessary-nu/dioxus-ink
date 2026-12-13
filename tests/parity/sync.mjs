import {PassThrough} from 'node:stream';
import {createElement as h} from 'react';
import {Text, useStdout} from 'ink';

export async function sync(observe, rust) {
    let write;
    function Panel({name}) {
        write = useStdout().write;
        return h(Text, null, name);
    }
    function markers(bytes) {
        return bytes.split('\0').map(chunk =>
            chunk.match(/\x1b\[\?2026[hl]|first|second|notice/g) ?? []);
    }
    const expected = [];
    for (const [interactive, isTTY, debug] of [
        [true, true, false], [true, false, false], [false, true, false],
        [true, undefined, false], [true, true, true],
    ]) {
        const stdout = Object.assign(new PassThrough(), {columns: 80, rows: 24});
        if (isTTY !== undefined) stdout.isTTY = isTTY;
        let bytes = '';
        stdout.on('data', data => { bytes += data; });
        const options = {interactive, stdout, debug, maxFps: 0};
        await observe(h(Panel, {name: 'first'}), options, async (_, app) => {
            for (const name of ['first', 'second']) {
                bytes += '\0';
                app.rerender(h(Panel, {name}));
                await app.waitUntilRenderFlush();
            }
            bytes += '\0';
            write('notice\n');
            bytes += '\0';
        });
        expected.push(markers(bytes));
    }
    return [expected, rust('sync').split('\x01').slice(0, -1).map(markers)];
}
