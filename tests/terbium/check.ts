import { openAsBlob, writeFileSync, openSync, writeSync, closeSync, ftruncateSync } from 'node:fs';
import { FlashArchive } from '$lib/flasher/archive';
import { runFastbootFlash } from '$lib/flasher/fastboot-runner';

const blob = await openAsBlob(process.argv[2]);
const zip = await FlashArchive.open(blob as unknown as Blob);
console.log('ok      Terbium opens it:', zip.meta.name, zip.meta.version, `(${zip.meta.steps.length} steps)`);
if (zip.stock) throw new Error('read as a stock dump');
for (const e of zip.entries.values()) console.log('       ', e.name, e.uncompressedSize, 'bytes, method', e.method);

// A device that only remembers what it is told to write. 3600 MiB is the smallest storage in use.
const DISK = 3600 * 1024 * 1024;
const out = process.env.FLASHED ?? '/var/tmp/thingrevived-terbium/flashed.img';
const fd = openSync(out, 'w'); ftruncateSync(fd, DISK);
let target: [number, number] | undefined, staged: Uint8Array = new Uint8Array(), written = 0;
const commands: string[] = [];
const boots: Record<number, number> = {};
const device: any = new Proxy({
	maxDownloadSize: async () => 0x8000000,
	setRawTarget: async (_: string, lba: number, sectors: number) => { if ((lba + sectors) * 512 > DISK) throw new Error('past the end of the storage'); target = [lba, sectors]; },
	clearRawTarget: async () => { target = undefined; },
	erase: async () => { commands.push(`erase ${target}`); },
	flash: async (to: string) => {
		const boot = /^mmc0boot([01])$/.exec(to);
		if (boot) { boots[+boot[1]] = staged.length; return; }
		if (to !== 'tb' || !target) throw new Error(`unexpected place to write: ${to}`);
		if (staged.length > target[1] * 512) throw new Error('more data than room');
		writeSync(fd, staged, 0, staged.length, target[0] * 512); written += staged.length;
	},
	download: async (d: Uint8Array) => { staged = d.slice(); },
	console: async (c: string) => { commands.push(c); return ''; },
	selectHwpart: async () => {},
	getvar: async () => ''
}, { get(t: any, k: string) { if (k in t || k === 'then') return t[k]; throw new Error(`the pretend device has no ${k}`); } });

let last = '';
await runFastbootFlash(device, zip.meta, zip, { onStep: (s: any) => { if (s.label !== last) { last = s.label; console.log(`step    ${s.stepIndex + 1}/${s.totalSteps} ${s.label}`); } }, onLog: (m: string) => console.log('log    ', m) } as any);
closeSync(fd);
if (boots[0] !== boots[1] || !boots[0]) throw new Error('both boot partitions should get the same image');
console.log('commands sent:', commands.join(' | ') || 'none', `; boot partitions ${boots[0]} bytes each`);
console.log(`ok      every step ran, ${(written / 1048576).toFixed(0)} MiB sent to the main storage`);
writeFileSync(out + '.done', '');
