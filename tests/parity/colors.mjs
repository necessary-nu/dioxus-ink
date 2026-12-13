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

export async function palette(observe) {
    const basic = ['black', 'red', 'green', 'yellow', 'blue', 'magenta', 'cyan', 'white'];
    function swatches(bright) {
        const names = basic.map(name => bright ? name + 'Bright' : name);
        names.push(bright ? 'grey' : 'gray');
        const color = bright ? 'yellow' : 'magentaBright';
        const backgroundColor = bright ? 'cyan' : 'blueBright';
        return h(Box, {flexDirection: 'column'}, names.map((name, key) =>
            h(Text, {key, color, backgroundColor}, 'L',
                span(name, 'F'), h(Text, {backgroundColor: name}, 'B'), 'R')));
    }
    const frames = [];
    await observe(swatches(false), {debug: true}, async (state, app) => {
        await app.waitUntilRenderFlush();
        frames.push(state.out);
        state.out = '';
        app.rerender(swatches(true));
        await app.waitUntilRenderFlush();
        frames.push(state.out);
    });
    return frames.join('\n');
}
