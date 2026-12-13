import {createElement as h} from 'react';
import {Box, Newline, Text, renderToString} from 'ink';

const BEL = '\x07';
const ST = '\x1b\\';
const link = (url, value, {params = '', end = BEL, close = true} = {}) =>
    `\x1b]8;${params};${url}${end}${value}${close ? `\x1b]8;;${end}` : ''}`;

// Normalize SGR/OSC nesting order without weakening span, style or terminator checks.
function parseLine(line) {
    const cells = [];
    const linkEvents = [];
    let fg = null;
    let bg = null;
    let activeLink = null;
    for (let i = 0; i < line.length;) {
        if (line[i] === '\x1b' && line[i + 1] === '[') {
            const end = line.indexOf('m', i + 2);
            const code = line.slice(i + 2, end);
            if (code === '' || code === '0') {
                fg = null;
                bg = null;
            } else if (code === '39') {
                fg = null;
            } else if (code === '49') {
                bg = null;
            } else if (/^(3[0-8]|9[0-7])/.test(code)) {
                fg = code;
            } else if (/^(4[0-8]|10[0-7])/.test(code)) {
                bg = code;
            }
            i = end + 1;
            continue;
        }
        if (line[i] === '\x1b' && line[i + 1] === ']') {
            const bel = line.indexOf('\x07', i + 2);
            const st = line.indexOf('\x1b\\', i + 2);
            const end = bel !== -1 && (st === -1 || bel < st) ? bel + 1 : st + 2;
            const seq = line.slice(i, end);
            linkEvents.push(seq);
            activeLink = seq === '\x1b]8;;\x07' || seq === '\x1b]8;;\x1b\\' ? null : seq;
            i = end;
            continue;
        }
        cells.push([line[i], fg, bg, activeLink]);
        i++;
    }
    return {cells, linkEvents, endLink: activeLink, endFg: fg, endBg: bg};
}

export function links(actual) {
    const exactCases = [
        [6, h(Text, null, link('https://a.test', 'hello world'))],
        [6, h(Text, null, link('https://a.test', 'hello world', {end: ST}))],
        [4, h(Text, null, '\x9d8;id=1;https://c1.test\x9cabcdefg\x9d8;;\x9c')],
        [6, h(Text, {wrap: 'hard'}, link('https://a.test', 'ab界cdef'))],
        [4, h(Text, {wrap: 'hard'}, link('https://a.test', 'a界b界c'))],
        [5, h(Text, null, 'a ' + link('https://a.test', '界界x') + ' b')],
        [4, h(Text, {wrap: 'hard'}, link('https://a.test', 'abcdef', {params: 'id=a:k=v'}))],
        [12, h(Text, null, link('https://a.test', 'ab\n\ncd'))],
        [12, h(Text, {color: 'red'}, link('https://a.test', 'ab', {close: false}), h(Newline), 'cd\x1b]8;;\x07')],
        [4, h(Text, null, link('https://a.test', 'abcdef\nghijkl'))],
        [4, h(Text, null, link('https://a.test', 'abcdef\ngh', {end: ST}))],
        [4, h(Text, null, link('https://a.test', 'ab\ncdefgh', {end: ST}))],
        [12, h(Text, {color: 'red'}, 'x', link('https://a.test', 'ab'), 'y')],
        [12, h(Text, null, '\x1b]8;;https://a.test\x07a\x1b[31mb\x1b[39mc\x1b]8;;\x07')],
        [12, h(Text, {color: 'red'}, '\x1b]8;;https://a.test\x07a\x1b[34mb\x1b[0mc\x1b]8;;\x07')],
        [12, h(Text, null, link('https://a.test', 'ab') + link('https://b.test', 'cd', {end: ST}))],
        [12, h(Text, null, '\x1b]8;;https://a.test\x07ab\x1b]8;;https://b.test\x07cd\x1b]8;;\x07')],
        [12, h(Text, null, 'a\x1b]0;title\x07b\x9d2;hi\x9cc' + link('https://e.test', '') + 'd\x1b]8;nosemi\x07e')],
        [12, h(Text, null, 'f\x1b]8;;https://cut.test')],
        [12, h(Text, null, link('https://open.test', 'tail', {close: false}))],
        [6, h(Box, {backgroundColor: 'blue', width: 6}, h(Text, null, link('https://a.test', 'ab')))],
        [5, h(Text, {wrap: 'truncate-end', color: 'red'}, link('https://a.test', 'abcdefg'))],
        [5, h(Text, {wrap: 'truncate-start', color: 'red'}, link('https://a.test', 'abcdefg'))],
        [5, h(Text, {wrap: 'truncate-middle', color: 'red'}, link('https://a.test', 'abcdefg'))],
        [4, h(Text, {wrap: 'truncate-end'}, link('https://a.test', 'a界bc'))],
        [4, h(Text, {wrap: 'truncate-start'}, link('https://a.test', 'ab界c'))],
        [5, h(Text, {wrap: 'truncate-middle'}, link('https://a.test', 'a界bc界d'))],
        [2, h(Text, {wrap: 'truncate-end'}, link('https://a.test', '界abc'))],
        [5, h(Text, {wrap: 'truncate-end', color: 'red'}, link('https://a.test', 'ab') + 'cdefg')],
        [6, h(Text, {wrap: 'truncate-middle'}, 'ab' + link('https://a.test', 'cdefgh') + 'ij')],
        [5, h(Text, {wrap: 'truncate-end'}, link('https://a.test', 'abcdef\nghijkl'))],
        [1, h(Text, {wrap: 'truncate-end', color: 'red'}, link('https://a.test', 'abcdef'))],
        [5, h(Text, {wrap: 'truncate-end'}, '\x9d8;id=2;https://st.test\x9cabcdefg\x9d8;;\x9c')],
        [4, h(Box, {width: 4, overflow: 'hidden', contentOffsetX: 1},
            h(Box, {width: 6, flexShrink: 0}, h(Text, null, link('https://a.test', '界bc界'))))],
    ];
    const nestedSpan = renderToString(
        h(Text, null, '\x1b]8;;https://a.test\x07a', h(Text, {color: 'blue'}, 'b\nc'), 'd\x1b]8;;\x07'),
        {columns: 12},
    );
    const reference = [
        ...exactCases.map(([columns, element]) => renderToString(element, {columns})),
        nestedSpan.split('\n').map(parseLine),
    ];
    const actualParts = actual.split('\0');
    const actualNested = actualParts.pop();
    return [reference, [...actualParts, actualNested.split('\n').map(parseLine)]];
}
