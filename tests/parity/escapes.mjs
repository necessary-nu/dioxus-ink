import {createElement as h} from 'react';
import {Box, Text, renderToString} from 'ink';

export function escapes() {
    const samples = [
        '\x1b[38:5:202;48:2:0:16:80:144mab界cdefg\x1b[0m!',
        '\x9b38:2::9:33:99;48:5:37;4:3mabcdefg\x1b[4:0mhi\x1b[0m!',
        '\x1b[38:2:7:8:9;4:1ma\x1b[4:mb\x1b[4:2mc\x1b[24md',
        '\x1b[31mA\x1b[38:2:4:5:6:7;58:2:3:4:5;1mB\x1b[48:5:212:2mC\x1b[0m!',
        'A\x1b[4;8HB\x9b2JC\x1b[KD\x9b13DE\x1b[?25lF',
        'G\x1b7H\x1b8I\x1b#8J\x1b[1 qK\x9b?25lL',
        'a\x1b[1;?3mb\x1b[1;3 mc\x1b[3',
    ];
    return renderToString(h(Box, {flexDirection: 'column'},
        ...samples.map(value => h(Text, {wrap: 'hard'}, value))), {columns: 6});
}
