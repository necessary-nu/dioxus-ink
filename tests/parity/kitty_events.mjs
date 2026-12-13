import {createElement as h} from 'react';
import {useFocus, useFocusManager, useInput} from 'ink';
import {flushTicks, formatKeyEvent} from './input_keys.mjs';

function extractControls(bytes) {
    const matches = bytes.match(/\x1b\[[<>]\d*u/g);
    return matches ? matches.join(',') : 'none';
}

async function runSession(observe, kittyKeyboard, sequences, exitOnCtrlC = false) {
    const events = [];
    function Listener() {
        useInput((input, key) => {
            events.push(formatKeyEvent(input, key));
        });
        return null;
    }
    const result = await observe(
        h(Listener),
        {interactive: true, exitOnCtrlC, kittyKeyboard},
        async ({stdin}, instance) => {
            for (const seq of sequences) {
                stdin.write(seq);
                await flushTicks();
                await instance.waitUntilRenderFlush();
            }
        },
    );
    return `${extractControls(result.out)}=>${events.join('|')}`;
}

async function runFocusSession(observe, sequences) {
    const trace = [];
    let current = '-';
    function FocusProbe() {
        const manager = useFocusManager();
        current = manager.activeId ?? '-';
        useFocus({id: 'a', autoFocus: true});
        useFocus({id: 'b'});
        useInput((input, key) => {
            trace.push(formatKeyEvent(input, key));
        });
        return null;
    }
    const result = await observe(
        h(FocusProbe),
        {
            interactive: true,
            exitOnCtrlC: false,
            kittyKeyboard: {
                mode: 'enabled',
                flags: ['disambiguateEscapeCodes', 'reportEventTypes'],
            },
        },
        async ({stdin}, instance) => {
            trace.push(`focus:${current}`);
            for (const seq of sequences) {
                stdin.write(seq);
                await flushTicks();
                await instance.waitUntilRenderFlush();
                trace.push(`focus:${current}`);
            }
        },
    );
    return `${extractControls(result.out)}=>${trace.join('|')}`;
}

const PHASE_SEQUENCES = [
    'a',
    '\x1b[A',
    '\x1b[Z',
    '\x1b[1;5R',
    '\x1b[97u',
    '\x1b[97;5u',
    '\x1b[1;5A',
    '\x1b[3~',
    '\x1b[97;1:1u',
    '\x1b[97;1:2u',
    '\x1b[97;1:3u',
    '\x1b[97;:2u',
    '\x1b[97;:3u',
    '\x1b[97;1:0u',
    '\x1b[97;1:4u',
    '\x1b[27;1:1u',
    '\x1b[27;1:2u',
    '\x1b[27;1:3u',
    '\x1b[127;1:2u',
    '\x1b[127;1:3u',
    '\x1b[57414;1:2u',
    '\x1b[57414;1:3u',
    '\x1b[1;5:1A',
    '\x1b[1;5:2A',
    '\x1b[1;5:3A',
    '\x1b[3;1:1~',
    '\x1b[3;1:2~',
    '\x1b[3;1:3~',
    '\x1b[57427;1:2~',
    '\x1b[57427;1:3~',
];

const MODIFIER_SEQUENCES = [
    'a',
    '\x1b[A',
    '\x1b[Z',
    '\x1ba',
    '\x1bA',
    '\x1b1',
    '\x1bÉ',
    '\x1b ',
    '\x1b\r',
    '\x1b\t',
    '\x1b\x7f',
    '\x1b\x08',
    '\x1b\x01',
    '\x1b\x00',
    '\x1b\x1b[A',
    '\x1b[1;3R',
    '\x1b[1;9R',
    '\x1b[97;2u',
    '\x1b[97;3u',
    '\x1b[97;5u',
    '\x1b[97;9u',
    '\x1b[97;17u',
    '\x1b[97;33u',
    '\x1b[97;35u',
    '\x1b[97;65u',
    '\x1b[97;65;65u',
    '\x1b[97;129u',
    '\x1b[57399;129;48u',
    '\x1b[97;25u',
    '\x1b[97;193u',
    '\x1b[97;61u',
    '\x1b[97;256:1u',
    '\x1b[97;256:2u',
    '\x1b[97;256:3u',
    '\x1b[1;9A',
    '\x1b[1;17B',
    '\x1b[1;33C',
    '\x1b[1;65D',
    '\x1b[1;129F',
    '\x1b[1;256:2H',
    '\x1b[3;9:3~',
    '\x1b[3;256:3~',
];

const FOCUS_SEQUENCES = [
    '\x1b[9;65u',
    '\x1b[9;129u',
    '\x1b[9;9u',
    '\x1b[9;17u',
    '\x1b[9;33u',
    '\x1b[9;1:3u',
    '\x1b[27;9u',
    '\x1b[27;1:3u',
    '\x1b[27;65u',
];

const ALTERNATE_SEQUENCES = [
    '\x1b[97;2u',
    '\x1b[49;2u',
    '\x1b[1089;5u',
    '\x1b[97:65;2u',
    '\x1b[49:33;2u',
    '\x1b[97:65;2;65u',
    '\x1b[49:33;2;33u',
    '\x1b[1089::99;5u',
    '\x1b[1089::99;1:2u',
    '\x1b[1089:1057:99;6u',
    '\x1b[1089:1057:99;2:3;1057u',
    '\x1b[97:65:97;2:2u',
    '\x1b[97:;2u',
    '\x1b[97:9999999:97;2u',
    '\x1b[9999999:65:97;2u',
    '\x1b[97:65:;2u',
    '\x1b[97:65:97:1;2u',
    '\x1b[57414:13;2u',
];

const ASSOCIATED_TEXT_SEQUENCES = [
    '\x1b[97;1u',
    '\x1b[97;2u',
    '\x1b[9;1u',
    '\x1b[13;1u',
    '\x1b[57399;129u',
    '\x1b[57376;1u',
    '\x1b[97;2;65u',
    '\x1b[97;65;65u',
    '\x1b[9;1;9u',
    '\x1b[13;1;10u',
    '\x1b[57399;129;48u',
    '\x1b[97;1;97:98:99u',
    '\x1b[101;1;101:769u',
    '\x1b[97;1;128512:30028u',
    '\x1b[97;;72:105u',
    '\x1b[57376;1;120:121u',
    '\x1b[97;1:2;65:66u',
    '\x1b[97;1:3;97:98u',
    '\x1b[97;1;97:55296:9999999::98u',
    '\x1b[97;1;27:97u',
    '\x1b[97;1;u',
];

export async function kittyEvents(observe) {
    const sections = [];

    sections.push(await runSession(observe, {mode: 'disabled'}, PHASE_SEQUENCES));
    sections.push(await runSession(observe, {mode: 'enabled', flags: ['disambiguateEscapeCodes']}, PHASE_SEQUENCES));
    sections.push(await runSession(observe, {mode: 'enabled', flags: ['reportEventTypes']}, PHASE_SEQUENCES));
    sections.push(await runSession(observe, {mode: 'enabled', flags: ['disambiguateEscapeCodes', 'reportEventTypes']}, PHASE_SEQUENCES));

    sections.push(await runSession(
        observe,
        {mode: 'enabled', flags: ['disambiguateEscapeCodes', 'reportEventTypes']},
        ['\x1b[99;5:3u', '\x1b[99;5:2u', 'x'],
        true,
    ));
    sections.push(await runSession(
        observe,
        {mode: 'enabled', flags: ['disambiguateEscapeCodes', 'reportAlternateKeys']},
        ['\x1b[67;5u', 'x'],
        true,
    ));
    sections.push(await runSession(
        observe,
        {mode: 'enabled', flags: ['disambiguateEscapeCodes', 'reportAlternateKeys']},
        ['\x1b[99:67;5u', 'x'],
        true,
    ));

    sections.push(await runSession(observe, {mode: 'disabled'}, MODIFIER_SEQUENCES));
    sections.push(await runSession(
        observe,
        {mode: 'enabled', flags: ['disambiguateEscapeCodes', 'reportEventTypes', 'reportAssociatedText']},
        MODIFIER_SEQUENCES,
    ));
    sections.push(await runFocusSession(observe, FOCUS_SEQUENCES));

    sections.push(await runSession(observe, {mode: 'disabled'}, ALTERNATE_SEQUENCES));
    sections.push(await runSession(observe, {mode: 'enabled', flags: ['disambiguateEscapeCodes']}, ALTERNATE_SEQUENCES));
    sections.push(await runSession(observe, {mode: 'enabled', flags: ['reportAlternateKeys']}, ALTERNATE_SEQUENCES));
    sections.push(await runSession(
        observe,
        {mode: 'enabled', flags: ['reportAlternateKeys', 'reportEventTypes', 'reportAssociatedText']},
        ALTERNATE_SEQUENCES,
    ));

    sections.push(await runSession(observe, {mode: 'disabled'}, ASSOCIATED_TEXT_SEQUENCES));
    sections.push(await runSession(observe, {mode: 'enabled', flags: ['reportAllKeysAsEscapeCodes']}, ASSOCIATED_TEXT_SEQUENCES));
    sections.push(await runSession(observe, {mode: 'enabled', flags: ['reportAssociatedText']}, ASSOCIATED_TEXT_SEQUENCES));
    sections.push(await runSession(
        observe,
        {
            mode: 'enabled',
            flags: [
                'disambiguateEscapeCodes',
                'reportEventTypes',
                'reportAlternateKeys',
                'reportAssociatedText',
            ],
        },
        ASSOCIATED_TEXT_SEQUENCES,
    ));

    return sections.join('\n') + '\n';
}
