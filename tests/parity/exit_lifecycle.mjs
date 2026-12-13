import { execFileSync } from 'node:child_process';
import { PassThrough, Writable } from 'node:stream';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { createElement as h, useState } from 'react';
import { render, Text, useApp, useInput } from 'ink';

function classifyResolved(value) {
    if (value === undefined) return 'empty';
    if (typeof value === 'number') return 'int:' + value;
    if (typeof value === 'boolean') return 'bool:' + value;
    if (typeof value === 'string') return 'str:' + value;
    return 'other:' + typeof value;
}

function makeSlowInteractive() {
    const events = [];
    const pending = [];
    let hold = false;
    let sawWrite = false;
    let sawAck = false;
    let bytes = '';
    const stdout = Object.assign(
        new Writable({
            write(chunk, _, done) {
                const raw = String(chunk);
                bytes += raw;
                if (hold && raw.includes('\x1b[?25h')) {
                    if (!sawWrite) {
                        sawWrite = true;
                        events.push('W_SHUTDOWN');
                    }
                    pending.push(() => {
                        if (!sawAck) {
                            sawAck = true;
                            events.push('A_SHUTDOWN');
                        }
                        done();
                    });
                    return;
                }
                if (hold && pending.length > 0) {
                    pending.push(done);
                    return;
                }
                done();
            },
        }),
        { isTTY: true, columns: 20, rows: 10 },
    );
    const stdin = Object.assign(new PassThrough(), { isTTY: true, setRawMode() {} });
    return {
        stdout,
        stdin,
        events,
        setHold(value) {
            hold = value;
        },
        release() {
            hold = false;
            while (pending.length) pending.shift()();
        },
        getBytes() {
            return bytes;
        },
    };
}

async function runExplicit(name, trigger) {
    const io = makeSlowInteractive();
    let doExit;
    function ExplicitApp() {
        const { exit } = useApp();
        doExit = exit;
        useInput(() => {});
        return h(Text, null, 'live');
    }
    const inst = render(h(ExplicitApp), {
        stdin: io.stdin,
        stdout: io.stdout,
        interactive: true,
        patchConsole: false,
    });
    await inst.waitUntilRenderFlush();
    io.events.length = 0;

    let settled = 0;
    const first = inst.waitUntilExit().then(
        (value) => {
            settled++;
            io.events.push('SETTLED');
            return classifyResolved(value);
        },
        (error) => {
            settled++;
            io.events.push('SETTLED');
            return 'err:' + error.message;
        },
    );
    const second = inst.waitUntilExit().then(
        (value) => classifyResolved(value),
        (error) => 'err:' + error.message,
    );

    io.setHold(true);
    trigger(doExit, inst);
    await new Promise((resolve) => setTimeout(resolve, 20));
    const beforeAck = settled;
    io.events.push('BEFORE_ACK');
    io.release();
    const [outcome, secondOutcome] = await Promise.all([first, second]);
    return {
        name,
        outcome,
        beforeAck,
        settled,
        secondOutcome,
        order: io.events.join(','),
        bytes: io.getBytes(),
    };
}

async function childIdlePipe() {
    const events = [];
    let bytes = '';
    let settled = 0;
    let sawWrite = false;
    let sawBeforeAck = false;
    let sawAck = false;
    const stdout = Object.assign(
        new Writable({
            write(chunk, _, done) {
                const raw = String(chunk);
                bytes += raw;
                if (raw.length > 0) {
                    if (!sawWrite) {
                        sawWrite = true;
                        events.push('W_SHUTDOWN');
                    }
                    setTimeout(() => {
                        if (!sawBeforeAck) {
                            sawBeforeAck = true;
                            events.push('BEFORE_ACK');
                        }
                        if (!sawAck) {
                            sawAck = true;
                            events.push('A_SHUTDOWN');
                        }
                        done();
                    }, 20);
                    return;
                }
                done();
            },
        }),
        { isTTY: false, columns: 20, rows: 10 },
    );
    const stdin = Object.assign(new PassThrough(), { isTTY: false });
    const inst = render(h(Text, null, 'idle-pipe'), {
        stdin,
        stdout,
        interactive: false,
        patchConsole: false,
    });
    let beforeAck = 0;
    const p = inst.waitUntilExit().then((value) => {
        settled++;
        events.push('SETTLED');
        return classifyResolved(value);
    });
    const outcome = await p;
    beforeAck = events.indexOf('BEFORE_ACK') < events.indexOf('SETTLED') ? 0 : settled;
    process.stdout.write(
        JSON.stringify({
            name: 'idle-pipe',
            outcome,
            beforeAck,
            settled,
            secondOutcome: outcome,
            order: events.join(','),
            bytes,
        }),
    );
}

async function childIdleInteractive() {
    const events = [];
    let bytes = '';
    let settled = 0;
    let hold = false;
    let sawWrite = false;
    let sawBeforeAck = false;
    let sawAck = false;
    const stdout = Object.assign(
        new Writable({
            write(chunk, _, done) {
                const raw = String(chunk);
                bytes += raw;
                if (hold && raw.includes('\x1b[?25h')) {
                    if (!sawWrite) {
                        sawWrite = true;
                        events.push('W_SHUTDOWN');
                    }
                    setTimeout(() => {
                        if (!sawBeforeAck) {
                            sawBeforeAck = true;
                            events.push('BEFORE_ACK');
                        }
                        if (!sawAck) {
                            sawAck = true;
                            events.push('A_SHUTDOWN');
                        }
                        done();
                    }, 20);
                    return;
                }
                done();
            },
        }),
        { isTTY: true, columns: 20, rows: 10 },
    );
    const stdin = Object.assign(new PassThrough(), { isTTY: true, setRawMode() {} });
    const inst = render(h(Text, null, 'idle-tty'), {
        stdin,
        stdout,
        interactive: true,
        patchConsole: false,
    });
    await inst.waitUntilRenderFlush();
    hold = true;
    const outcome = await inst.waitUntilExit().then((value) => {
        settled++;
        events.push('SETTLED');
        return classifyResolved(value);
    });
    const beforeAck = events.indexOf('BEFORE_ACK') < events.indexOf('SETTLED') ? 0 : settled;
    process.stdout.write(
        JSON.stringify({
            name: 'idle-interactive',
            outcome,
            beforeAck,
            settled,
            secondOutcome: outcome,
            order: events.join(','),
            bytes,
        }),
    );
}

async function childActiveThenIdle() {
    const events = [];
    let bytes = '';
    let settled = 0;
    let hold = false;
    let sawWrite = false;
    let sawBeforeAck = false;
    let sawAck = false;
    const stdout = Object.assign(
        new Writable({
            write(chunk, _, done) {
                const raw = String(chunk);
                bytes += raw;
                if (hold && raw.includes('\x1b[?25h')) {
                    if (!sawWrite) {
                        sawWrite = true;
                        events.push('W_SHUTDOWN');
                    }
                    setTimeout(() => {
                        if (!sawBeforeAck) {
                            sawBeforeAck = true;
                            events.push('BEFORE_ACK');
                        }
                        if (!sawAck) {
                            sawAck = true;
                            events.push('A_SHUTDOWN');
                        }
                        done();
                    }, 20);
                    return;
                }
                done();
            },
        }),
        { isTTY: true, columns: 20, rows: 10 },
    );
    let keepAlive;
    const stdin = Object.assign(new PassThrough(), {
        isTTY: true,
        setRawMode(on) {
            if (on && !keepAlive) keepAlive = setInterval(() => {}, 1000);
            if (!on && keepAlive) {
                clearInterval(keepAlive);
                keepAlive = undefined;
            }
        },
    });
    function Toggle() {
        const [active, setActive] = useState(true);
        useInput(
            (ch) => {
                if (ch === 'd') setActive(false);
            },
            { isActive: active },
        );
        return h(Text, null, active ? 'listening' : 'finished');
    }
    const inst = render(h(Toggle), {
        stdin,
        stdout,
        interactive: true,
        patchConsole: false,
    });
    await inst.waitUntilRenderFlush();
    const exitPromise = inst.waitUntilExit().then((value) => {
        settled++;
        events.push('SETTLED');
        return classifyResolved(value);
    });
    setTimeout(() => {
        events.push('ACTIVE_' + settled);
        hold = true;
        stdin.write('d');
    }, 20);
    const outcome = await exitPromise;
    const beforeAck = events.indexOf('BEFORE_ACK') < events.indexOf('SETTLED') ? 0 : settled;
    process.stdout.write(
        JSON.stringify({
            name: 'active-then-idle',
            outcome,
            beforeAck,
            settled,
            secondOutcome: outcome,
            order: events.join(','),
            bytes,
        }),
    );
}

function runPtyIdle(command) {
    const script = `
import json, os, pty, select, subprocess, sys, termios
from terminal import resize
master, slave = pty.openpty()
try:
    resize(slave, 40)
    before = termios.tcgetattr(slave)
    res = subprocess.run(sys.argv[1:], stdin=slave, stdout=slave, stderr=subprocess.PIPE, timeout=5)
    after = termios.tcgetattr(slave)
    for s in (before, after):
        s[3] &= ~getattr(termios, "PENDIN", 0)
    if res.returncode != 0 or after != before:
        raise RuntimeError(f"rc={res.returncode} restored={after == before} err={res.stderr!r}")
    data = bytearray()
    while select.select([master], [], [], 0)[0]:
        data.extend(os.read(master, 65536))
    print(json.dumps(data.decode()))
finally:
    os.close(slave)
    os.close(master)
`;
    return JSON.parse(
        execFileSync('python3', ['-B', '-c', script, ...command], {
            encoding: 'utf8',
            timeout: 10000,
        }),
    );
}

async function normalizeRecord(record, terminal) {
    const base = [
        record.name,
        record.outcome,
        record.beforeAck,
        record.settled,
        record.secondOutcome,
        record.order,
    ];
    if (record.name === 'idle-pipe') {
        return [...base, record.bytes];
    }
    const [screen] = await terminal([record.bytes]);
    return [...base, screen.lines, screen.cursor[2]];
}

export async function exitLifecycle(terminal, binary, rust) {
    const self = fileURLToPath(import.meta.url);
    const inkRecords = [
        await runExplicit('empty', (exit) => {
            exit();
            exit('ignored');
        }),
        await runExplicit('zero', (exit) => {
            exit(0);
            exit('ignored');
        }),
        await runExplicit('string', (exit) => {
            exit('saved');
            exit('ignored');
        }),
        await runExplicit('bool', (exit) => {
            exit(false);
            exit('ignored');
        }),
        await runExplicit('error', (exit) => {
            exit(new Error('aborted'));
            exit('ignored');
        }),
        await runExplicit('manual', (_exit, inst) => {
            inst.unmount();
        }),
        ...['idle-pipe', 'idle-interactive', 'active-then-idle'].map((mode) =>
            JSON.parse(
                execFileSync(process.execPath, [self, mode], {
                    encoding: 'utf8',
                    timeout: 10000,
                }),
            ),
        ),
    ];

    const rustRaw = rust('exit-lifecycle').split('\x01');
    const rustRecords = rustRaw.map((entry) => {
        const [name, outcome, beforeAck, settled, secondOutcome, order, bytes] = entry.split('\0');
        return {
            name,
            outcome,
            beforeAck: Number(beforeAck),
            settled: Number(settled),
            secondOutcome,
            order,
            bytes,
        };
    });

    const inkNormalized = [];
    const rustNormalized = [];
    for (let i = 0; i < inkRecords.length; i++) {
        inkNormalized.push(await normalizeRecord(inkRecords[i], terminal));
        rustNormalized.push(await normalizeRecord(rustRecords[i], terminal));
    }

    const inkPtyBytes = runPtyIdle([process.execPath, self, 'pty-idle']);
    const rustPtyBytes = runPtyIdle([binary, 'exit-pty-idle']);
    const [inkPty] = await terminal([inkPtyBytes], 40);
    const [rustPty] = await terminal([rustPtyBytes], 40);
    inkNormalized.push(['pty-idle', inkPty.lines, inkPty.cursor[2]]);
    rustNormalized.push(['pty-idle', rustPty.lines, rustPty.cursor[2]]);

    return [inkNormalized, rustNormalized];
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
    const mode = process.argv[2];
    if (mode === 'idle-pipe') await childIdlePipe();
    else if (mode === 'idle-interactive') await childIdleInteractive();
    else if (mode === 'active-then-idle') await childActiveThenIdle();
    else if (mode === 'pty-idle') {
        render(h(Text, null, 'pty-idle'), { patchConsole: false });
    }
}
