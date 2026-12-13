import {createElement as h} from 'react';
import {Static, Text} from 'ink';

export async function staticItems(observe) {
    const lists = ['AB', 'ABC', 'AXC', 'CXA', 'C', 'CD', 'CD', '', 'E'];
    const calls = [];
    const snapshots = [];
    const view = (step) => h(Static, {
        key: step < 6 ? 'first' : 'next',
        items: [...lists[step]],
    }, (item, index) => {
        const label = index + item;
        calls.push(label);
        return h(Text, {key: item}, label);
    });
    await observe(view(0), {}, async (state, instance) => {
        for (let step = 0; step < lists.length; step++) {
            if (step > 0) instance.rerender(view(step));
            await instance.waitUntilRenderFlush();
            snapshots.push(calls.join(',') + '|' + state.out);
        }
    });
    return snapshots.join('\0');
}
