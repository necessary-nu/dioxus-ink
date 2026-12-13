import { createElement as h } from 'react';
import { Box, Text, Newline, Spacer, Transform, renderToString } from 'ink';
import { escapes } from './escapes.mjs';

export const text = (value, props) => h(Text, props, value);
export const box = (props, ...children) => h(Box, props, ...children);
export const column = (...children) => box({ flexDirection: 'column' }, ...children);
export const string = (element, columns) => renderToString(element, { columns });
export const renderCases = {
    children: () => {
        const between = (child) => box({ gap: 2 }, text('L'), child, text('R'));
        const cases = [
            between(h(Text)),
            between(text('')),
            between(''),
            between(h(Text, null, 0, text(42))),
            box({}, 'raw'),
            ' ',
            h(Text, null, 'x', text(box({}, text('bad')))),
        ];
        return cases.map((element) => {
            try {
                return string(element, 80);
            } catch (error) {
                return error.message;
            }
        }).join('\0');
    },
    components: () =>
        string(
            column(
                box({}, h(Text, null, 'a', text('b')), h(Spacer), text('end')),
                h(
                    Transform,
                    { transform: (s, i) => i + '-' + s },
                    'line',
                    h(Newline, { count: 2 }),
                    'end'
                )
            ),
            16
        ),
    flex: () =>
        string(
            box(
                { paddingX: 1, gap: 1, height: 3, alignItems: 'center' },
                box({ width: '50%', justifyContent: 'center' }, text('a')),
                box({ marginLeft: 1, flexGrow: 1, justifyContent: 'flex-end' }, text('b'))
            ),
            16
        ),
    position: () =>
        string(
            box(
                { flexDirection: 'row-reverse', flexWrap: 'wrap', gap: 1 },
                ...['one', 'two', 'three'].map((s) => box({ width: 7 }, text(s))),
                box({ display: 'none' }, text('hidden')),
                box({ position: 'absolute', left: 0, top: 1 }, text('+'))
            ),
            16
        ),
    scroll: () =>
        string(
            box(
                { width: 6, height: 1, overflow: 'hidden', contentOffsetX: 2, contentOffsetY: 1 },
                box({ flexShrink: 0, width: 8, flexDirection: 'column' }, text('top\nA界bcdef'))
            ),
            8
        ),
    escapes,
    wrap: () =>
        string(
            column(
                h(Text, null, '界 e', text('\u0301'), ' test'),
                text('a bcdefgh\nsecond', { wrap: 'hard' })
            ),
            6
        ),
    truncate: () =>
        string(
            column(
                ...['truncate-start', 'truncate-middle', 'truncate-end', 'truncate'].map((wrap) =>
                    text('abcdefgh\n1234567', { wrap })
                )
            ),
            6
        ),
    borders: () =>
        string(
            column(
                ...[
                    'single',
                    'round',
                    'double',
                    'bold',
                    'singleDouble',
                    'doubleSingle',
                    'classic',
                    'arrow',
                ].map((borderStyle) =>
                    box({ borderStyle, borderColor: 'red', borderBottom: false }, text('x'))
                )
            ),
            6
        ),
    spans: () =>
        string(
            h(
                Text,
                { color: 'red', bold: true },
                'R',
                text('B', { color: 'blue', underline: true, backgroundColor: 'yellow' }),
                text('I', { italic: true, strikethrough: true, dimColor: true, inverse: true })
            ),
            6
        ),
};
