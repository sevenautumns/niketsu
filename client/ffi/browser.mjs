// The checks of browser.sh: niketsu in a page (browser.html) in a headless
// Firefox, driven over WebDriver BiDi, in a room with the two desktops of
// the communicator's example `desk`. Fails when a check does.
//
// node browser.mjs <folder> <desk>: the folder holds the page in page/, and
// the profile of the Firefox is made in it.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import path from 'node:path';
import readline from 'node:readline';

const [folder, deskProgram] = process.argv.slice(2);
const sleep = ms => new Promise(done => setTimeout(done, ms));
const started = Date.now();
const log = (...said) => console.log(((Date.now() - started) / 1000).toFixed(1).padStart(6), ...said);
const freePort = () => new Promise(done => {
  const server = net.createServer().listen(0, '127.0.0.1', () => {
    const { port } = server.address();
    server.close(() => done(port));
  });
});
const [relayPort, pagePort, driverPort] = [await freePort(), await freePort(), await freePort()];

// the page, over HTTP
const types = { html: 'text/html', js: 'text/javascript', wasm: 'application/wasm', webm: 'video/webm' };
const server = http.createServer((asked, answer) => {
  const name = path.basename(new URL(asked.url, 'http://here').pathname) || 'index.html';
  const file = path.join(folder, 'page', name);
  if (!fs.existsSync(file)) return answer.writeHead(404).end();
  answer.writeHead(200, { 'content-type': types[name.split('.').pop()] ?? 'text/plain' });
  fs.createReadStream(file).pipe(answer);
}).listen(pagePort, '127.0.0.1');

// the relay and the two desktops: a line to alice is answered with how
// alice and bob are, a line each
const desk = spawn(deskProgram, [String(relayPort)], { stdio: ['pipe', 'pipe', 'ignore'] });
const lines = [];
readline.createInterface({ input: desk.stdout }).on('line', line => lines.push(line));
const tell = async line => {
  const at = lines.length;
  desk.stdin.write(line + '\n');
  while (lines.length < at + 2) await sleep(20);
  return lines.slice(at, at + 2);
};
const desks = async () => (await tell('state')).map(line => ({
  line,
  paused: /paused=true/.test(line),
  position: +/pos=([\d.]+)/.exec(line)[1],
  playing: /playing=(\S*)/.exec(line)[1],
}));
while (!lines.includes('READY')) {
  if (desk.exitCode !== null) throw new Error('the desktops did not start');
  await sleep(50);
}
lines.length = 0;

// a Firefox of its own, with the system's libraries and not those of a Nix
// shell. A video may play without a click; a peer on this machine is reached
// over loopback, which Firefox offers only when asked to, and without taking
// itself for offline.
fs.mkdirSync(path.join(folder, 'profile'));
const prefs = [
  '"media.autoplay.default", 0',
  '"media.autoplay.blocking_policy", 0',
  '"network.manage-offline-status", false',
  '"media.peerconnection.ice.loopback", true',
  '"media.navigator.streams.fake", true',
  '"media.navigator.permission.disabled", true',
  '"permissions.default.microphone", 1',
];
fs.writeFileSync(path.join(folder, 'profile', 'user.js'), prefs.map(pref => `user_pref(${pref});\n`).join(''));
const { LD_LIBRARY_PATH, ...env } = process.env;
const firefox = spawn('firefox', ['--headless', '--no-remote', '--profile', path.join(folder, 'profile'),
  `--remote-debugging-port=${driverPort}`, 'about:blank'], { stdio: 'ignore', env: { ...env, HOME: folder } });

let session;
for (let tries = 0; tries < 100 && !session; tries++) {
  await sleep(300);
  session = await new Promise(done => {
    const socket = new WebSocket(`ws://127.0.0.1:${driverPort}/session`);
    socket.onopen = () => done(socket);
    socket.onerror = () => done(null);
  });
}
if (!session) throw new Error('Firefox did not answer');
const console_ = [];
let asked = 0;
const waiting = {};
session.onmessage = message => {
  const said = JSON.parse(message.data);
  if (said.id) waiting[said.id](said);
  else if (said.method === 'log.entryAdded') console_.push(`${said.params.level}: ${said.params.text}`);
};
const ask = (method, params = {}) => new Promise(done => {
  waiting[++asked] = done;
  session.send(JSON.stringify({ id: asked, method, params }));
});
await ask('session.new', { capabilities: {} });
await ask('session.subscribe', { events: ['log.entryAdded'] });
const context = (await ask('browsingContext.getTree')).result.contexts[0].context;
const open = query => ask('browsingContext.navigate', { context, url: `http://127.0.0.1:${pagePort}/${query}`, wait: 'complete' });
// what `expression` comes to in the page, through JSON
const page = async expression => {
  const answer = await ask('script.evaluate', {
    expression: `(async () => JSON.stringify((await (${expression})) ?? null))()`,
    target: { context }, awaitPromise: true, userActivation: true,
  });
  const value = answer.result?.result?.value;
  if (value === undefined) throw new Error(`${expression}: ${JSON.stringify(answer.result?.exceptionDetails?.text ?? answer)}`);
  return JSON.parse(value);
};
const shown = () => page('window.shown');
const film = () => page('({ address: film.currentSrc, at: film.currentTime, paused: film.paused, ready: film.readyState })');

let failed = 0;
const until = async (what, holds, patience = 20000) => {
  const since = Date.now();
  let error;
  while (Date.now() - since < patience) {
    try {
      if (await holds()) return log('ok  ', what);
    } catch (thrown) {
      error = thrown;
    }
    await sleep(100);
  }
  failed++;
  log('FAIL', what, error?.message ?? '');
  log('     shown:', JSON.stringify(await shown().catch(() => null)).slice(0, 1500));
  log('     film:', JSON.stringify(await film().catch(() => null)));
  for (const { line } of await desks()) log('    ', line);
};

try {
  // a page that was told of no relay reaches the default one at 443
  await open('');
  await until('niketsu starts in a page', () => page('window.started === true'));
  await until('it reaches its relay at 443', async () => (await shown()).settings.port === 443);

  await open(`?relay=${relayPort}`);
  await until('niketsu starts with the relay on this machine', () => page('window.started === true'));

  // what a page cannot do is offered nowhere
  await until('sharing and streaming are not offered', async () => {
    const now = await shown();
    const not = ['ShareVideo', 'StopSharing', 'StreamFromUser', 'RescanLibrary', 'StopScan', 'SetKeepSharing'];
    return !now.canShare && !now.canStream && not.every(action => now.notOffered.includes(action));
  });
  await until('and the help does not list them', async () => {
    const listed = (await page('JSON.parse(help(""))')).map(action => action.name);
    const words = await page('window.words');
    const not = [words.shareVideo, words.streamFromUser, words.rescanLibrary, words.keepSharing];
    return listed.length > 0 && listed.includes(words.joinRoom) && not.every(word => !listed.includes(word));
  });

  // the library is the folders picked; a video plays from a blob: address
  const search = query => page(`niketsu.search_library(${JSON.stringify(query)}).then(JSON.parse)`);
  const revoked = addresses => page(`Promise.all(${addresses}.map(address => fetch(address).then(() => false, () => true)))
    .then(gone => gone.every(Boolean))`);
  await page(`fetch('film.webm').then(answer => answer.blob()).then(film => {
    const address = () => URL.createObjectURL(film);
    window.picked = { videos: [address(), address(), address()], again: [address(), address(), address()], more: [address()] };
    niketsu.add_folder('videos', ['ep1.webm', 'ep2.webm', 'notes.txt'], picked.videos, [Date.now(), Date.now(), Date.now()]);
  })`);
  await until('a folder picked is in the library, without what is no video', async () => {
    const now = await shown();
    const folders = JSON.stringify(now.folders) === JSON.stringify([{ id: 'videos', name: 'videos', place: null }]);
    return folders && (await search('ep')).length === 2 && (await search('notes')).length === 0;
  });
  await page(`niketsu.add_folder('videos', ['ep1.webm', 'ep2.webm', 'ep3.webm'], picked.again, [Date.now(), Date.now(), Date.now()])`);
  await until('a folder picked again replaces the one of its name', async () =>
    (await shown()).folders.length === 1 && (await search('ep')).length === 3);
  await until('and the browser has been given back its addresses', () => revoked('picked.videos'));
  await page(`niketsu.add_folder('more', ['extra.webm'], picked.more, [Date.now()])`);
  await until('a second folder is in the library', async () =>
    (await shown()).folders.length === 2 && (await search('extra')).length === 1);
  await page(`niketsu.remove_folder('more')`);
  await until('a folder removed is gone from it', async () =>
    (await shown()).folders.length === 1 && (await search('extra')).length === 0 && (await search('ep')).length === 3);
  await until('and the browser has been given back its addresses', () => revoked('picked.more'));

  // in the room with the two desktops
  await page(`niketsu.join_room('web', 'e2e', 'secret')`);
  await until('the page is in the room with alice and bob', async () => {
    const now = await shown();
    return now.inRoom && now.users.length === 3;
  }, 40000);
  await tell('say hello from alice');
  await until("alice's line is in the page's chat", async () =>
    (await shown()).chat.some(line => line.text === 'hello from alice' && line.author === 'alice'));
  await page(`niketsu.send_message('typed in the page ä é 港')`);
  await until("the page's line reaches both desktops", async () =>
    (await desks()).every(desk => desk.line.includes('typed in the page ä é 港')));

  await tell('select');
  await until('the playlist of the room is shown, ep1 playing', async () => {
    const now = await shown();
    return now.playlist.length === 2 && now.playing === 'ep1.webm';
  });
  await until("the page's video has loaded the picked file", async () => {
    const now = await film();
    return now.address.startsWith('blob:') && now.ready >= 2;
  });
  await page('niketsu.toggle_ready()');
  await until('the page is ready', async () => (await shown()).ready);

  // the desktops lead
  await tell('play');
  await until("alice plays: the page's video plays", async () => !(await film()).paused);
  await tell('seek 30');
  await until("alice goes to 30 s: the page's video is there", async () => {
    const { at } = await film();
    return at > 29.5 && at < 33;
  });
  await tell('pause');
  await until("alice pauses: the page's video stops", async () => (await film()).paused);

  // the page leads, as its controls do
  await page('niketsu.user_resumes()');
  await until('the page resumes: both desktops play', async () => (await desks()).every(desk => !desk.paused));
  await until('and its own video plays', async () => !(await film()).paused);
  await page('niketsu.user_seeks(60)');
  await until('the page goes to 60 s: both desktops are there', async () =>
    (await desks()).every(desk => desk.position > 59.5 && desk.position < 63));
  await page('niketsu.user_pauses()');
  await until('the page pauses: both desktops stop', async () => (await desks()).every(desk => desk.paused));
  await until('and its own video has stopped', async () => (await film()).paused);
  await page(`niketsu.play('ep2.webm')`);
  await until('the page plays ep2: the room plays it', async () =>
    (await shown()).playing === 'ep2.webm' && (await desks()).every(desk => desk.playing === 'ep2.webm'));

  // what the browser keeps
  await until("the room's playlist is kept", async () => {
    const kept = await page(`Object.keys(localStorage).filter(key => key.startsWith('niketsu/playlist/e2e/'))`);
    return kept.length === 1;
  });
  await until('the config is kept, without the password and the folders', async () => {
    const config = await page(`JSON.parse(localStorage.getItem('niketsu/config'))`);
    return config.username === 'web' && config.room === 'e2e' && !config.password && config.media_dirs.length === 0;
  });
  await open(`?relay=${relayPort}`);
  await until('niketsu starts again', () => page('window.started === true'));
  await until('with what it kept', async () => {
    const { joinForm, folders } = await shown();
    return joinForm.username === 'web' && joinForm.room === 'e2e' && joinForm.password === '' && folders.length === 0;
  });
  await page('niketsu.read_saved_playlists()');
  await until('the saved playlist of the room is read and found', async () => {
    const found = await page(`JSON.parse(niketsu.search_saved_playlists('e2e'))`);
    return found.length === 1 && found[0].title.startsWith('e2e, ') && found[0].videos.join() === 'ep1.webm,ep2.webm';
  });
} catch (error) {
  failed++;
  log('FAIL', error.message);
} finally {
  if (failed) console.log(console_.slice(-40).join('\n'));
  log(failed ? `${failed} FAILED` : 'ALL OK');
  session.close();
  firefox.kill();
  desk.kill();
  server.close();
  server.closeAllConnections();
  process.exitCode = failed ? 1 : 0;
}
