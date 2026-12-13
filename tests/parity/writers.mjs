import {createElement as h} from 'react';
import {Text, useCursor, useStdout, useStderr, useWindowSize} from 'ink';
import {setTimeout as delay} from 'node:timers/promises';

async function traces(observe, interactive) {
    let output, errors;
    function Panel() {
        output = useStdout();
        errors = useStderr();
        const {columns, rows} = useWindowSize();
        useCursor().setCursorPosition({x: 2, y: 0});
        return h(Text, null, 'live ' + columns + 'x' + rows);
    }
    const chunks = [];
    function capture(state) {
        chunks.push(state.out, state.err);
        state.out = '';
        state.err = '';
    }
    const state = await observe(h(Panel), {interactive}, async (state, instance) => {
        capture(state);
        output.write('α');
        capture(state);
        errors.write('warn');
        capture(state);
        output.write('first\nsecond\n');
        errors.write('ing\n');
        capture(state);
        Object.assign(state.stdout, {columns: 18, rows: 11});
        state.stdout.emit('resize');
        await delay(50);
        await instance.waitUntilRenderFlush();
        capture(state);
        errors.write('note\n');
        output.write('\x1b[34mblue\x1b[39m\n');
        capture(state);
        if (!interactive) {
            output.stdout.write('direct');
            errors.stderr.write('raw');
            capture(state);
        }
    });
    capture(state);
    return chunks;
}

export async function writers(observe, terminal, rust) {
    const [pipe, live] = rust('writers').split('\x01').map(part => part.split('\0'));
    const output = async (data) => [
        await terminal(data.filter((_, i) => i % 2 === 0)),
        data.filter((_, i) => i % 2 === 1),
    ];
    return [
        [await traces(observe, false), await output(await traces(observe, true))],
        [pipe, await output(live)],
    ];
}
