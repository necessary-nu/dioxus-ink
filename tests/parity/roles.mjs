import {readFileSync} from 'node:fs';
import {createElement as h} from 'react';
import {Box, Text} from 'ink';

export async function roles(observe) {
    const names = readFileSync(new URL('./roles.txt', import.meta.url), 'utf8').trim().split('\n');
    const box = (role, ...children) => h(Box, {'aria-role': role}, ...children);
    const label = (value) => h(Text, null, value);
    const groups = names.map((role, i) => {
        const parent = names[(i + 1) % names.length];
        return h(Box, {key: role, flexDirection: 'column'},
            box(role, label('one'), label('two')),
            box(role, label('outer'), box(role, label('same'))),
            box(parent, label('outer'), box(role, label('different'))),
            box(role, box(undefined, box(role, label('indirect')))));
    });
    const scene = h(Box, {flexDirection: 'column'}, ...groups);
    return (await observe(scene, {isScreenReaderEnabled: true})).out;
}
