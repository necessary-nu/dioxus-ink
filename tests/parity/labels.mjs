import {createElement as h} from 'react';
import {Box, Static, Text, Transform, useInput} from 'ink';
import {setTimeout as delay} from 'node:timers/promises';

export async function labels(observe) {
    const snapshots = [];
    for (const isScreenReaderEnabled of [false, true]) {
        const calls = new Set();
        function Probe({name}) {
            calls.add('mount-' + name);
            useInput(() => calls.add('key-' + name));
            return h(Text, null, name);
        }
        const probe = name => h(Probe, {name});
        const transform = value => {
            calls.add('transform-' + value);
            return value.toUpperCase();
        };
        const items = h(Static, {items: ['past']}, item => {
            calls.add('history');
            return h(Text, {key: item}, item);
        });
        const view = h(Box, {flexDirection: 'column'},
            h(Box, {'aria-hidden': true}, items, probe('hidden')),
            h(Box, {'aria-label': 'named', 'aria-role': 'button'}, probe('box')),
            h(Box, {'aria-label': ''}, probe('fallback')),
            h(Text, {'aria-label': 'spoken'}, probe('text')),
            h(Text, {'aria-label': ''}, probe('empty')),
            h(Transform, {accessibilityLabel: 'read', transform}, probe('label')),
            h(Transform, {accessibilityLabel: '', transform}, probe('silent')),
            h(Transform, {transform}, probe('plain')),
            h(Text, null, 'a', h(Transform, {transform}, 'word'), 'b'),
        );
        const {out} = await observe(view, {isScreenReaderEnabled}, async ({stdin}) => {
            stdin.write('x');
            await delay(10);
        });
        snapshots.push([...calls].sort().join(',') + '|' + out);
    }
    return snapshots.join('\0');
}
