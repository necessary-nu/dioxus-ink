import {createElement as h} from 'react';
import {Box, Text, renderToString} from 'ink';

const span = (color, value) => h(Text, {color}, value);
const row = (backgroundColor, child) => h(Box, {backgroundColor, width: 10}, child);

export function depth() {
    const nested = h(Text, {color: '#f60'}, 'A',
        span('rgb( 70, 120 , 255 )', 'B'), 'C',
        span('ansi256( 222 )', 'D'), 'E',
        span('bogus', 'F'), span('', 'G'), span('#oops', 'H'));
    const gray = h(Text, null, span('#050505', 'K'), span('#808080', 'L'),
        span('#FAFAFA', 'M'), span('ansi256(9)', 'N'), span('ansi256(  3 )', 'O'));
    return renderToString(h(Box, {flexDirection: 'column'},
        nested, gray, row('#aBd', span('#123456', 'abc')),
        row('invalid', span('rgb(1,2)', 'xyz')),
        row('ansi256( 29 )', span('rgb(255, 0, 153)', 'rgb')),
        row('rgb(10, 255, 240)', span(false, 'bg')),
        row('', span(undefined, 'plain'))), {columns: 12});
}
