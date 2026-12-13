import {createElement as h} from 'react';
import {Box, Text} from 'ink';

const states = [
    {selected: true, busy: true, readonly: true, checked: true, required: true,
        expanded: true, disabled: true, multiline: true, multiselectable: true},
    {busy: false, expanded: true, required: false, checked: true},
    {disabled: true, selected: false},
    {disabled: false, selected: false},
    {checked: true},
    undefined,
];

function view(state) {
    const item = (role) => h(Box, {'aria-role': role, 'aria-state': state}, h(Text, null, 'item'));
    return h(Box, {flexDirection: 'column'}, item('option'), item(undefined));
}

export async function readerStates(observe) {
    const outputs = [];
    for (let i = 0; i < states.length; i++) {
        const first = Math.max(0, i - 1);
        const result = await observe(view(states[first]), {isScreenReaderEnabled: true}, async (_, app) => {
            if (i !== first) app.rerender(view(states[i]));
        });
        outputs.push(result.out);
    }
    return outputs.join('\0');
}
