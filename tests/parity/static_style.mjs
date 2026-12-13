import {createElement as h} from 'react';
import {Box, Static, Text} from 'ink';

const styles = {
    defaults: {},
    absolute: {position: 'absolute', top: 1, left: 2, width: 6, flexDirection: 'row-reverse', gap: 1},
    relative: {position: 'relative', top: 1, left: 2, width: 6, flexDirection: 'column-reverse'},
    static: {position: 'static', top: 1, left: 2, width: 6},
    wrap: {width: 4, textWrap: 'truncate-end'},
    narrow: {},
    inherited: {width: 6, paddingLeft: 1},
    explicit: {width: 6, paddingLeft: 1, backgroundColor: 'green'},
};

function scene(name, style) {
    const colored = name === 'inherited' || name === 'explicit';
    const items = name === 'wrap' || name === 'narrow' ? ['abcdefghij', 'uvwxyz'] : ['AB', 'C'];
    const history = h(Static, {items, style}, (value, key) =>
        h(Text, {key, wrap: name === 'wrap' && key === 1 ? 'truncate-end' : 'wrap'}, value));
    return h(Box, {width: 10, backgroundColor: colored ? 'red' : undefined},
        h(Box, {
            flexDirection: 'column', width: name === 'narrow' ? 5 : 8,
            backgroundColor: colored ? 'blue' : undefined,
        }, h(Text, null, 'top'), history, h(Text, null, 'live')));
}

async function visibility(observe, ancestor) {
    const steps = ['', 'A', 'A', 'AB', 'ABC', 'ABCD', 'ABCD', 'ABCDE'];
    function frame(step) {
        const hidden = step === 1 || step === 4;
        const style = {display: hidden && !ancestor ? 'none' : 'flex'};
        const history = h(Static, {style, items: [...steps[step]]}, value => h(Text, {key: value}, value));
        return h(Box, {flexDirection: 'column'},
            h(Box, {display: hidden && ancestor ? 'none' : 'flex'}, history),
            h(Text, null, 'live'));
    }
    const writes = [];
    const result = await observe(frame(0), {}, async (state, instance) => {
        for (let step = 0; step < steps.length; step++) {
            if (step > 0) instance.rerender(frame(step));
            await instance.waitUntilRenderFlush();
            writes.push(state.out);
        }
    });
    return [...writes, result.out].join('|');
}

export async function staticStyle(observe, terminal, rust) {
    const reference = [];
    const actual = [];
    const chunks = rust('static-style').split('\0');
    for (const [name, style] of Object.entries(styles)) {
        const state = await observe(scene(name, style), {interactive: true, maxFps: 1000});
        reference.push(await terminal([state.out]));
        actual.push(await terminal([chunks.shift()]));
    }
    for (const ancestor of [false, true]) reference.push(await visibility(observe, ancestor));
    return [reference, [...actual, ...chunks]];
}
