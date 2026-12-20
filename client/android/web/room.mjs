// A room to try the page in by hand: a relay on this machine, alice who
// hosts and bob (the testlab's `desk`: they have no window and no video, their
// players hold what niketsu tells them), and the page's folder over HTTP.
// Until Ctrl+C. What is typed here is told to alice. Started by room.sh.
//
// node room.mjs <folder with videos/> <desk> <page> [firefox]
//
// The page is served as it was built, but for one line: with ?ws it asks for
// the microphone, as the checks' pages do, unless the address says
// microphone=no. A browser tells a page the addresses of its machine only
// once it trusts it with one, and on one machine there may be no other way
// to alice; nothing is recorded, and a page on the internet asks for none.
// With `firefox` a Firefox of its own opens the page, with a new, empty
// profile that is set to find its address on this machine alone and asks
// nothing.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import readline from 'node:readline';

const [folder, deskProgram, built, own] = process.argv.slice(2);
const WS = +(process.env.WS ?? 17801), HTTP = +(process.env.HTTP ?? 8000);
const microphone = `<script type="module">
const asked = new URLSearchParams(location.search);
if (asked.has('ws') && asked.get('microphone') !== 'no') window.microphone = await navigator.mediaDevices.getUserMedia({ audio: true }).catch(error => console.log('microphone: ' + error));
</script>
`;

const types = { html: 'text/html', js: 'text/javascript', mjs: 'text/javascript', wasm: 'application/wasm', ttf: 'font/ttf', txt: 'text/plain' };
http.createServer((asked, answer) => {
  const name = decodeURIComponent(new URL(asked.url, 'http://here').pathname).slice(1) || 'index.html';
  const file = path.join(built, name);
  if (name.includes('..') || !fs.existsSync(file) || fs.statSync(file).isDirectory()) return answer.writeHead(404).end();
  const type = types[name.split('.').pop()] ?? 'application/octet-stream';
  if (name === 'index.html') {
    const page = fs.readFileSync(file, 'utf8').replace('<script type="module">', microphone + '<script type="module">');
    return answer.writeHead(200, { 'content-type': type, 'cache-control': 'no-store' }).end(page);
  }
  answer.writeHead(200, { 'content-type': type, 'content-length': fs.statSync(file).size, 'cache-control': 'no-store' });
  fs.createReadStream(file).pipe(answer);
}).listen(HTTP, '127.0.0.1');

const desk = spawn(deskProgram, [String(WS)], { stdio: ['pipe', 'pipe', 'inherit'] });
const said = readline.createInterface({ input: desk.stdout });
await new Promise(ready => said.once('line', ready));
said.on('line', line => console.log('  ' + line));

const address = `http://localhost:${HTTP}/?ws=${WS}`;
let its = '';
if (own === 'firefox') {
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'niketsu-room-'));
  const prefs = ['"network.manage-offline-status", false', '"media.peerconnection.ice.loopback", true',
    '"media.navigator.streams.fake", true', '"media.navigator.permission.disabled", true', '"permissions.default.microphone", 1'];
  fs.writeFileSync(path.join(profile, 'user.js'), prefs.map(pref => `user_pref(${pref});\n`).join(''));
  const { LD_LIBRARY_PATH, ...env } = process.env;
  spawn(process.env.FIREFOX ?? 'firefox', ['--no-remote', '--profile', profile, address], { stdio: 'ignore', env });
  its = `   A Firefox of its own has it open: use that one.\n`;
}
console.log(`The room e2e is there: alice hosts it and bob is in it.

1. Open ${address} and allow the microphone (nothing is recorded:
   on one machine a browser tells its address only to a page it trusts with one).
   If joining fails in your own browser: room.sh firefox
${its}2. Join: any name, room e2e, password secret.
3. Menu, Library folders, Add folder: pick
   ${path.resolve(folder, 'videos')}
   (ep1.webm and ep2.webm: a test picture with a counter and a tone, under the names alice and bob know).
4. Type here, each with Enter:
     select        alice puts ep1 and ep2 into the playlist and chooses ep1
     play | pause | seek 30      what alice does in her player
     say hello     a chat line of alice's
     state         where alice and bob are (also printed after each of the above)
   and use the page's own controls: alice's and bob's lines show what reached them.
`);
readline.createInterface({ input: process.stdin }).on('line', line => desk.stdin.write(line + '\n'));
const end = () => { desk.kill(); process.exit(0); };
process.on('SIGINT', end);
process.on('SIGTERM', end);
desk.on('exit', end);
