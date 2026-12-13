import {createElement as h} from 'react';
import {Box, Text, renderToString} from 'ink';

const widths = [0, 0.001, 0.25, 0.5, 0.75, 1, 0, 0.25, 0.49, 0.5, 0.25, 0.25, 0, 0.1, 0.25];
const modes = ['wrap', 'hard', 'truncate', 'truncate-start', 'truncate-middle', 'truncate-end'];

function samples(width, step) {
    return h(Box, {flexDirection: 'column'},
        h(Text, null, String(width)),
        ...modes.map((wrap) => h(Box, {key: wrap, flexDirection: 'column'},
            h(Text, null, wrap),
            h(Box, {width}, h(Text, {wrap}, 'A界' + step + '\nc\n\n界z')),
            h(Text, null, '|'),
            h(Box, {width, flexDirection: 'column'}, h(Text, {wrap}, 'a' + step)),
            h(Text, null, '!'))));
}

export async function width(observe) {
    const snapshots = [];
    await observe(samples(widths[0], 0), {debug: true}, async (state, instance) => {
        for (const [index, columns] of widths.entries()) {
            const step = index > 6 && index < 11 ? 6 : Math.min(index, 11);
            const view = samples(columns, step);
            if (index > 0) instance.rerender(view);
            await instance.waitUntilRenderFlush();
            if (step === index && state.out !== renderToString(view, {columns: 20}))
                throw Error('Ink live and fresh text layouts disagree at ' + columns);
            snapshots.push(state.out);
            state.out = '';
        }
    });
    return snapshots.join('\0');
}
