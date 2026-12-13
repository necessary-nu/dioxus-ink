import {PassThrough} from 'node:stream';
import {createElement as h, useLayoutEffect} from 'react';
import {Text, useStdout} from 'ink';

function Panel() {
    const {stdout, write} = useStdout();
    useLayoutEffect(() => () => {
        write('redraw\n');
        stdout.write('direct\n');
        stdout.write('cleanup\n');
    }, []);
    return h(Text, null, 'working');
}

export async function buffers(observe, terminal, rust) {
    const history = Array.from({length: 26}, (_, i) => 'row ' + i + '\n').join('');
    async function inspect(bytes) {
        const [mount, exit] = bytes.split('\0');
        const sequence = bytes.match(/\x1b\[\?1049[hl]|working|direct|cleanup|redraw/g);
        return [sequence, await terminal([history, mount, exit])];
    }
    const expected = [];
    for (const [isTTY, interactive] of [[true, true], [false, true], [false, false], [true, false]]) {
        const stdout = Object.assign(new PassThrough(), {isTTY, columns: 20, rows: 24});
        let bytes = '';
        stdout.on('data', data => { bytes += data; });
        await observe(h(Panel), {stdout, interactive, alternateScreen: true}, () => { bytes += '\0'; });
        expected.push(await inspect(bytes));
    }
    return [expected, await Promise.all(rust('buffers').split('\x01').map(inspect))];
}
