import {PassThrough} from 'node:stream';
import {createElement as h} from 'react';
import {Box, Static, Text, useStdout, useStderr} from 'ink';

const stages = [
    ['A', 1], ['A', 1], ['A', 2], ['AB', 2], ['AB', 2], ['ABCD', 3],
    ['AXCD', 3], ['A', 3], ['AX', 4], ['', 5], ['Z', 6], ['Z', 6, 'second'],
    ['ZY', 6, 'second'], [null, 7], [null, 7], ['Q', 8],
];

function panel([list, value, key = 'first']) {
    return h(Box, {flexDirection: 'column'},
        list === null ? null : h(Static, {key, items: [...list]},
            item => h(Text, {key: item, color: 'green'}, item)),
        h(Text, {bold: true}, 'count=' + value),
        h(Text, null, 'end'));
}

export async function debugUpdates(observe) {
    const snapshots = [];
    for (const interactive of [false, true]) {
        let output, errors;
        function Panel({stage}) {
            output = useStdout();
            errors = useStderr();
            return panel(stage);
        }
        const events = [];
        const stderr = new PassThrough();
        stderr.on('data', data => events.push('E' + data));
        const stdout = Object.assign(new PassThrough(), {isTTY: true, columns: 20, rows: 1});
        stdout.on('data', data => events.push('W' + data));
        const options = {stdout, stderr, interactive, debug: true, maxFps: 1, onRender: () => events.push('C')};
        await observe(h(Panel, {stage: stages[0]}), options, async (_, app) => {
            for (const [step, stage] of stages.entries()) {
                if (step) app.rerender(h(Panel, {stage}));
                snapshots.push(events.splice(0).join('\x01'));
            }
            output.write('notice');
            errors.write('warning');
            output.stdout.write('direct');
            snapshots.push(events.splice(0).join('\x01'));
        });
        snapshots.push(events.join('\x01'));
    }
    return snapshots.join('\0');
}
