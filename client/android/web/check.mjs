// The checks of check.sh: a room in a browser. A Firefox of its own, driven
// over WebDriver BiDi, in a room with the two desktops of the testlab's
// example `desk`. Fails when a check does.
//
// - Without drawing, always: the probe (build/probe), where a script asks
//   through the Kotlin the screens ask through and reads what they are handed.
// - Drawn, where the browser has WebGL: the page itself (build/page), walked
//   by clicks and keys as a person's, at the places the page tells of (the
//   hidden tree Compose keeps for a screen reader), with pictures in shots/.
//   The browser's own full screen only in a window (WINDOW=1): a headless
//   Firefox is granted none.
//
// node check.mjs <folder> <desk> <build>: the folder holds film.webm, and the
// profile of the Firefox and the pictures are made in it.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import path from 'node:path';
import readline from 'node:readline';

const [folder, deskProgram, build] = process.argv.slice(2);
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

// a page's folder over HTTP, with ranges, which a video is sought by; the film beside it
const types = { html: 'text/html', js: 'text/javascript', mjs: 'text/javascript', wasm: 'application/wasm', webm: 'video/webm' };
let served = '';
const server = http.createServer((asked, answer) => {
  const name = decodeURIComponent(new URL(asked.url, 'http://here').pathname).slice(1) || 'index.html';
  const file = name === 'film.webm' ? path.join(folder, name) : path.join(served, name);
  if (name.includes('..') || !fs.existsSync(file)) return answer.writeHead(404).end();
  const size = fs.statSync(file).size;
  const type = types[name.split('.').pop()] ?? 'application/octet-stream';
  const range = /bytes=(\d+)-(\d*)/.exec(asked.headers.range ?? '');
  if (!range) {
    answer.writeHead(200, { 'content-type': type, 'content-length': size, 'accept-ranges': 'bytes' });
    return fs.createReadStream(file).pipe(answer);
  }
  const from = +range[1], to = range[2] ? +range[2] : size - 1;
  answer.writeHead(206, { 'content-type': type, 'content-length': to - from + 1, 'content-range': `bytes ${from}-${to}/${size}` });
  fs.createReadStream(file, { start: from, end: to }).pipe(answer);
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

// A Firefox of its own, with the system's libraries and not those of a Nix
// shell, headless unless WINDOW is set. A video may play without a click, and
// a full screen be asked for by a script; a peer on this machine is reached
// over loopback, which Firefox offers only to a page that may use the
// microphone, and without taking itself for offline; the clipboard is read
// without a menu to confirm it.
fs.mkdirSync(path.join(folder, 'profile'));
const prefs = [
  '"media.autoplay.default", 0',
  '"media.autoplay.blocking_policy", 0',
  '"full-screen-api.allow-trusted-requests-only", false',
  '"full-screen-api.warning.timeout", 0',
  '"network.manage-offline-status", false',
  '"media.peerconnection.ice.loopback", true',
  '"media.navigator.streams.fake", true',
  '"media.navigator.permission.disabled", true',
  '"permissions.default.microphone", 1',
  '"dom.events.testing.asyncClipboard", true',
];
fs.writeFileSync(path.join(folder, 'profile', 'user.js'), prefs.map(pref => `user_pref(${pref});\n`).join(''));
const { LD_LIBRARY_PATH, ...env } = process.env;
const firefox = spawn(process.env.FIREFOX ?? 'firefox', [
  ...(process.env.WINDOW ? [] : ['--headless']), '--no-remote', '--profile', path.join(folder, 'profile'),
  `--remote-debugging-port=${driverPort}`, 'about:blank',
], { stdio: 'ignore', env: { ...env, HOME: folder } });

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
const dialogs = [];
let asked = 0;
const waiting = {};
session.onmessage = message => {
  const said = JSON.parse(message.data);
  if (said.id) waiting[said.id](said);
  else if (said.method === 'log.entryAdded') console_.push(`${said.params.level}: ${said.params.text}`);
  else if (said.method === 'input.fileDialogOpened') dialogs.push(said.params);
};
const ask = (method, params = {}) => new Promise(done => {
  waiting[++asked] = done;
  session.send(JSON.stringify({ id: asked, method, params }));
});
// the dialog for a file is left to the script, which answers it
await ask('session.new', { capabilities: { unhandledPromptBehavior: { file: 'ignore' } } });
await ask('session.subscribe', { events: ['log.entryAdded', 'input.fileDialogOpened'] });
const context = (await ask('browsingContext.getTree')).result.contexts[0].context;
const target = { context };
const resize = (width, height) => ask('browsingContext.setViewport', { context, viewport: { width, height } });
const open = (from, query) => {
  served = from;
  return ask('browsingContext.navigate', { context, url: `http://127.0.0.1:${pagePort}/${query}`, wait: 'complete' });
};
// what `expression` comes to in the page, through JSON
const page = async expression => {
  const answer = await ask('script.evaluate', {
    expression: `(async () => JSON.stringify((await (${expression})) ?? null))()`,
    target, awaitPromise: true, userActivation: true,
  });
  const value = answer.result?.result?.value;
  if (value === undefined) throw new Error(`${expression}: ${JSON.stringify(answer.result?.exceptionDetails?.text ?? answer)}`);
  return JSON.parse(value);
};
const film = () => page('({ address: film.currentSrc, at: film.currentTime, paused: film.paused, ready: film.readyState })');

// A folder dialog the page opened is answered with the film under the names
// alice and bob know, and a file that is no video, in a folder `videos`: the
// browser hands a script no folder, so the files are put into the dialog's
// own <input> as a person's pick would put them.
const answerFolderDialog = async () => {
  const since = Date.now();
  while (!dialogs.length && Date.now() - since < 5000) await sleep(50);
  const dialog = dialogs.shift();
  if (!dialog) throw new Error('no dialog for a folder was opened');
  if (!('webkitdirectory' in (dialog.element.value?.attributes ?? {}))) throw new Error('the dialog is not for a folder');
  await ask('script.callFunction', {
    functionDeclaration: `async pick => {
      const film = await (await fetch('/film.webm')).blob();
      const picked = new DataTransfer();
      for (const name of ['ep1.webm', 'ep2.webm', 'notes.txt']) {
        const file = new File([film], name, { type: 'video/webm', lastModified: Date.now() });
        Object.defineProperty(file, 'webkitRelativePath', { value: 'videos/' + name });
        picked.items.add(file);
      }
      pick.files = picked.files;
      pick.dispatchEvent(new Event('change'));
    }`,
    arguments: [dialog.element], target, awaitPromise: true,
  });
};

let failed = 0;
// what the page tells of, for a check that failed: the walk knows how to ask
let told = async () => null;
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
  log('     film:', JSON.stringify(await film().catch(() => null)));
  for (const { line } of await desks()) log('    ', line);
  const names = await told().catch(() => null);
  if (names) log('     the page tells of:', names.join(' | '));
};

// ---- without drawing: the probe ----
async function probe() {
  log('Without drawing: the probe, through the Kotlin the screens ask through.');
  await open(path.join(build, 'probe'), `?ws=${relayPort}`);
  await until('niketsu and the Kotlin of the screens have started', () => page('window.started === true'));
  const probed = (what, with_ = '') => page(`window.ask(${JSON.stringify(what)}, ${JSON.stringify(with_)})`);
  const shown = () => probed('shown');
  const noted = async (start, patience = 10000) => {
    const since = Date.now();
    while (Date.now() - since < patience) {
      const found = (await page('window.noted ?? []')).find(note => note.startsWith(start));
      if (found) return found;
      await sleep(100);
    }
    return null;
  };
  // a browser offers its address on loopback only to a page that may use the microphone
  await page('navigator.mediaDevices.getUserMedia({ audio: true }).then(() => true)');

  await until('the screens are handed the words of core', async () => /^Words\(niketsu=niketsu, menu=\S/.test(await probed('words')));
  await until('and what a page cannot do', async () =>
    /notOffered=\[ShareVideo, RescanLibrary, StopScan, SetKeepSharing\]/.test(await shown()));
  await until('the player counts as the screens show it', async () => / 1:02:05$/.test(await probed('playing')));

  await until('a library without folders holds no videos, and is not being scanned', async () => {
    const now = await shown();
    return /folders=\[\]/.test(now) && /library=0 videos/.test(now) && /scanning=false/.test(now);
  });
  await probed('folder');
  await answerFolderDialog().catch(error => log('     ', error.message));
  await until('the folder picked is in the library, without what is no video', async () => {
    const now = await shown();
    return /folders=\[Folder\(id=videos, name=videos, place=null\)\]/.test(now) && /library=2 videos/.test(now);
  });

  await probed('join', 'web|e2e|secret');
  await until('in the room with alice and bob', async () => {
    const now = await shown();
    return /inRoom=true/.test(now) && (now.match(/User\(/g) ?? []).length === 3;
  }, 40000);
  await tell('say hello from alice');
  await until("alice's line is a chat line of the screens", async () =>
    /ChatLine\(time=[\d:]+, author=alice, text=hello from alice, tone=\w+, own=false/.test(await shown()));
  await probed('say', 'typed in the page ä é 港');
  await until('a line sent through the screens reaches both desktops', async () =>
    (await desks()).every(desk => desk.line.includes('typed in the page ä é 港')));

  await tell('select');
  await until('the playlist is shown, ep1 playing', async () =>
    /PlaylistVideo\(name=ep1.webm, playing=true.*PlaylistVideo\(name=ep2.webm, playing=false.*playing=ep1.webm,/.test(await shown()));
  await until('the film plays the picked file from the browser', async () => {
    const now = await film();
    return now.address.startsWith('blob:') && now.ready >= 2;
  });
  await probed('search', 'ep2');
  await until('the library and the playlist are searched', async () => /found \[Found\(name=ep2.webm.*\] \[Found\(name=ep2.webm/.test(await noted('found') ?? ''));
  await probed('recent');
  await until('what was added recently is listed', async () => /recent \[.*ep1.webm/.test(await noted('recent') ?? ''));
  await page(`navigator.clipboard.writeText('no video at all')`);
  await probed('clipboard');
  await until('the clipboard is read, and what is no video said', async () => /clipboard Said\(text=\S/.test(await noted('clipboard') ?? ''));
  await probed('ready');
  await until('ready through the screens', async () => /ready=true/.test(await shown()));

  await tell('play');
  await until('alice plays: the film plays', async () => !(await film()).paused);
  await tell('seek 30');
  await until('alice seeks to 30 s: the film is there', async () => {
    const { at } = await film();
    return at > 29.5 && at < 33;
  });
  await tell('pause');
  await until('alice pauses: the film stops', async () => (await film()).paused);
  await probed('resume');
  await until('the screens resume: both desktops play, and the film', async () =>
    (await desks()).every(desk => !desk.paused) && !(await film()).paused);
  await probed('seek', '60');
  await until('the screens seek to 60 s: both desktops are there', async () =>
    (await desks()).every(desk => desk.position > 59.5 && desk.position < 63));
  await probed('pause');
  await until('the screens pause: both desktops stop, and the film', async () =>
    (await desks()).every(desk => desk.paused) && (await film()).paused);
  await probed('play', 'ep2.webm');
  await until('the screens choose ep2: the room plays it', async () =>
    /playing=ep2.webm,/.test(await shown()) && (await desks()).every(desk => desk.playing === 'ep2.webm'));
  await probed('move', 'ep2.webm|ep1.webm');
  await until('the screens move ep2 before ep1', async () => /PlaylistVideo\(name=ep2.webm.*PlaylistVideo\(name=ep1.webm/.test(await shown()));
  await probed('remove', 'ep1.webm');
  await until('the screens remove ep1: both desktops have one video', async () => (await desks()).every(desk => /playlist=1 /.test(desk.line)));
  await probed('undo');
  await until('and undo it', async () => (await desks()).every(desk => /playlist=2 /.test(desk.line)) && /canRedo=true/.test(await shown()));
}

// ---- drawn: the page, walked as a person walks it ----
async function walk() {
  log('Drawn: the page, by clicks and keys at the places it tells of.');
  const shots = path.join(folder, 'shots');
  fs.mkdirSync(shots, { recursive: true });
  let taken = 0;
  const shot = async name => {
    await sleep(400);
    const picture = await ask('browsingContext.captureScreenshot', { context });
    fs.writeFileSync(path.join(shots, `${String(++taken).padStart(2, '0')}-${name}.png`), Buffer.from(picture.result.data, 'base64'));
  };
  const mouse = { type: 'pointer', id: 'mouse', parameters: { pointerType: 'mouse' } };
  const act = actions => ask('input.performActions', { context, actions });
  const clickAt = async ({ x, y }) => {
    await act([{ ...mouse, actions: [
      { type: 'pointerMove', x: Math.round(x), y: Math.round(y), duration: 30 },
      { type: 'pointerDown', button: 0 }, { type: 'pause', duration: 40 }, { type: 'pointerUp', button: 0 },
    ] }]);
    await sleep(400);
  };
  const keys = text => [...text].flatMap(value => [{ type: 'keyDown', value }, { type: 'keyUp', value }]);
  const type = async text => {
    await act([{ type: 'key', id: 'keys', actions: keys(text) }]);
    await sleep(300);
  };
  const Key = { tab: '\uE004', enter: '\uE007', escape: '\uE00C', control: '\uE009' };
  const selectAll = () => act([{ type: 'key', id: 'keys', actions: [{ type: 'keyDown', value: Key.control }, ...keys('a'), { type: 'keyUp', value: Key.control }] }]);
  // Where a control is: the node of Compose's hidden tree for a screen reader
  // whose name it is, or whose text begins with it as a line of its own (a
  // row that can be touched is one node there, with all its lines), the
  // smallest of them, where it can be seen. The tree follows the screens a
  // moment later.
  const tree = `[...(document.getElementById('screens').shadowRoot?.getElementById('cmp_a11y_root')?.querySelectorAll('*') ?? [])]`;
  const place = name => page(`(() => {
    const named = ${tree}
      .filter(node => node.getAttribute('aria-label') === ${JSON.stringify(name)} || node.innerText?.split('\\n')[0].trim() === ${JSON.stringify(name)})
      .map(node => node.getBoundingClientRect())
      .filter(box => box.width > 0 && box.height > 0 && box.bottom > 0 && box.top < innerHeight)
      .sort((one, other) => one.width * one.height - other.width * other.height);
    return named[0] && { x: named[0].x + named[0].width / 2, y: named[0].y + named[0].height / 2, left: named[0].x, width: named[0].width };
  })()`);
  told = () => page(`[...new Set(${tree}.filter(node => !node.children.length)
    .map(node => node.getAttribute('aria-label') || node.innerText?.trim().replaceAll('\\n', ' / ')).filter(Boolean))].slice(0, 60)`);
  const fields = () => page(`${tree}.filter(node => node.hasAttribute('contenteditable'))
    .map(node => node.getBoundingClientRect()).filter(box => box.width > 0).sort((one, other) => one.top - other.top)
    .map(box => ({ x: box.x + box.width / 2, y: box.y + box.height / 2 }))`);
  const click = async name => {
    let at;
    for (const since = Date.now(); !(at = await place(name)) && Date.now() - since < 3000;) await sleep(100);
    if (!at) throw new Error(`nothing named ${name} is to be seen`);
    await clickAt(at);
  };
  const seen = async name => !!(await place(name));
  // the film lies where the screens put its picture
  const picture = () => page(`(() => { const box = film.getBoundingClientRect(); return { x: box.x + box.width / 2, y: box.y + box.height / 4 } })()`);
  const step = async (what, doing, holds, patience) => {
    try {
      await doing();
    } catch (error) {
      log('     ', error.message);
    }
    await until(what, holds, patience);
  };

  await resize(1280, 800);
  await open(path.join(build, 'page'), `?ws=${relayPort}`);
  await page('navigator.mediaDevices.getUserMedia({ audio: true }).then(() => true)');
  await until('the screens have drawn, and the name before them is gone', () => page(`!document.getElementById('name')`));
  const words = await page(`import(new URL('niketsu_ffi.js', document.baseURI)).then(niketsu => JSON.parse(niketsu.words()))`);
  await until('the page tells where its controls are', () => seen(words.joinRoom));
  await until('the film offers no window of its own', () => page('film.disablePictureInPicture'));
  const fonts = fs.globSync('page/*/fonts', { cwd: build }).length > 0;
  if (fonts) await until('the fonts for Japanese and emoji and the bold face are fetched', () =>
    page(`['fonts/ipaexg.ttf', 'fonts/emoji.ttf', 'fonts/roboto-bold.ttf'].every(font => performance.getEntriesByType('resource').some(entry => entry.name.endsWith(font)))`));
  else log('     the page was built without fonts: none checked');
  await shot('form');

  // a name of its own: the probe's user may not have left yet
  await step('joined by the form: alice and bob see page', async () => {
    const [username, room, password] = await fields();
    for (const [at, text] of [[username, 'page'], [room, 'e2e'], [password, 'secret']]) {
      await clickAt(at);
      await selectAll();
      await type(text);
    }
    await click(words.joinRoom);
  }, async () => (await desks()).every(desk => /users=[^ ]*page/.test(desk.line)), 40000);
  await shot('room');

  // the menu's page is named as its button is: the room is known by its chat
  const inRoom = async () => !(await seen(words.libraryFolders)) && await seen(words.sendMessage);
  await step('Esc goes back from the menu', async () => {
    await click(words.menu);
    await until('the menu is open', () => seen(words.libraryFolders));
    await type(Key.escape);
  }, inRoom);
  await step("the browser's Back goes back from the menu", async () => {
    await click(words.menu);
    await until('the menu is open', () => seen(words.libraryFolders));
    await ask('browsingContext.traverseHistory', { context, delta: -1 });
  }, inRoom);

  // the page keeps no folder: the playlist lies below the film of a wide window, with its way to more videos
  await step('a library without folders says so where videos are added', () => click(words.addToPlaylist),
    () => seen(words.noFolders));
  await shot('no-folders');
  await step('and Esc leads back to the room', () => type(Key.escape), inRoom);

  await step('a folder picked by the dialog is in the library', async () => {
    await click(words.menu);
    await click(words.libraryFolders);
    await click(words.addFolder);
    await answerFolderDialog();
  }, async () => await seen('videos'));
  await shot('library');
  await type(Key.escape);
  await sleep(300);
  await type(Key.escape);

  // a line for the pictures: whether the fonts fetched draw Japanese and emoji is for an eye
  await tell('say 直す 海 骨 こんにちは 😀');
  await tell('select');
  await until('the film has the picked file', async () => {
    const now = await film();
    return now.address.startsWith('blob:') && now.ready >= 2;
  });
  await step('a line typed in the chat reaches both desktops', async () => {
    // the chat's field is the lowest
    const chat = (await fields()).at(-1);
    await clickAt(chat);
    await type('typed in the page ä');
    await click(words.sendMessage);
  }, async () => (await desks()).every(desk => desk.line.includes('typed in the page ä')));
  await shot('chat');

  // a click on the film shows its controls; they go by themselves while it plays
  const controls = async () => {
    if (!(await seen(words.position))) await clickAt(await picture());
  };
  // Ready is a switch in a bar: the word before it answers no click, the switch does
  const notReady = () => page(`${tree}.some(node => /not ready: .*\\bpage\\b/.test(node.innerText ?? ''))`);
  await step('a click on the word Ready leaves the user as they were', async () => {
    const at = await place(words.ready);
    await clickAt({ x: at.left - 16, y: at.y });
    await sleep(1000);
  }, notReady);
  await step('a click on the switch sets the user ready', () => click(words.ready), async () => !(await notReady()));
  await tell('play');
  await until('alice plays: the film plays', async () => !(await film()).paused);
  await sleep(2000);
  await shot('playing');
  await step('the button on the film pauses: both desktops stop, and the film', async () => {
    await controls();
    await click(words.pause);
  }, async () => (await desks()).every(desk => desk.paused) && (await film()).paused);
  await shot('paused');
  const before = (await film()).at;
  await step('a click on the line of the film seeks: both desktops are where the film is', async () => {
    await controls();
    const line = await place(words.position);
    await clickAt({ x: line.left + line.width / 4, y: line.y });
  }, async () => {
    const [now, both] = [await film(), await desks()];
    return Math.abs(now.at - before) > 2 && both.every(desk => Math.abs(desk.position - now.at) < 1.5);
  });
  await step('the button on the film resumes: both desktops play, and the film', async () => {
    await controls();
    await click(words.resume);
  }, async () => (await desks()).every(desk => !desk.paused) && !(await film()).paused);
  await tell('pause');
  await until('alice pauses: the film stops', async () => (await film()).paused);

  // A headless Firefox is granted no full screen, whoever asks: there the
  // film fills its window and no more, and Esc is the screens' to answer.
  // A window without the focus is refused as well, and a run in a window
  // is there for the browser's own full screen: it fails without it.
  if (process.env.WINDOW) await focused();
  const refused = await page(`document.documentElement.requestFullscreen().then(() => document.exitFullscreen())
    .then(() => null, error => error + ', focus ' + document.hasFocus() + ', ' + document.visibilityState)`);
  const whole = refused === null;
  if (process.env.WINDOW && !whole) {
    failed++;
    log('FAIL', `the browser grants its window a full screen (${refused})`);
  }
  const filled = () => page(`(() => { const box = film.getBoundingClientRect(); return box.width > innerWidth - 2 && box.height > innerHeight - 2 })()`);
  await step('the button fills the screen with the film', async () => {
    await controls();
    await click(words.fullScreen);
  }, async () => !(await seen(words.menu)) && await filled() && (!whole || await page('!!document.fullscreenElement')));
  await shot('full-screen');
  if (whole) {
    await step('leaving the browser\'s full screen leaves the film\'s', () => page('document.exitFullscreen().then(() => true)'),
      async () => !(await page('!!document.fullscreenElement')) && await seen(words.menu) && !(await filled()));
  } else {
    log('     This browser grants no full screen, as a headless one: the film filled its window, the browser\'s own full screen was left out.');
    await step('Esc leaves the film\'s full screen', () => type(Key.escape), async () => await seen(words.menu) && !(await filled()));
  }

  // pictures beside the JVM's of the same sizes
  await resize(390, 780);
  await sleep(1000);
  await shot('narrow-390x780');
  await step("the glyphs of the room's bar choose what lies below it", async () => {
    await click(words.playlist);
    await until("the playlist lies below the room's bar", () => seen(words.searchPlaylist));
    await shot('narrow-playlist');
    await click(words.chat);
  }, inRoom);
  await step('the button beside Ready opens the options of the playback, and closes them', async () => {
    await click(words.playback);
    await until("the options lie where the room's bar chose", async () => await seen(words.speed) && !(await seen(words.sendMessage)));
    await shot('narrow-playback');
    await click(words.playback);
  }, async () => !(await seen(words.speed)) && await inRoom());
  // a wide window has the playlist below the film, always: chosen upright, it is the chat beside it
  const users = async () => await seen('alice') && !(await seen(words.sendMessage));
  await step('the playlist chosen upright is the chat beside a wide film, and the playlist upright again', async () => {
    await click(words.playlist);
    await resize(1280, 800);
    await sleep(1000);
    await until('wide, the playlist lies below the film and the chat beside it', async () =>
      await seen(words.searchPlaylist) && await seen(words.sendMessage) && !(await seen(words.playlist)));
    await shot('wide-1280x800');
    await resize(390, 780);
  }, async () => await seen(words.searchPlaylist) && !(await seen(words.sendMessage)));
  // the tree the controls are found in follows the window a moment later
  await resize(1280, 800);
  await sleep(1000);
  await step("at 1280 x 800 the glyphs of the room's bar change its column between the chat and the users, and the playlist stays below the film", async () => {
    await click(words.users);
    await until('the users lie beside the film, the playlist below it', async () => await users() && await seen(words.searchPlaylist));
    await shot('wide-users');
    await click(words.chat);
  }, async () => await inRoom() && !(await users()) && await seen(words.searchPlaylist));
  await step("wide, the options lie in the playlist's place, and leave the chat alone", async () => {
    await click(words.playback);
    await until('the options lie below the film, beside the chat', async () =>
      await seen(words.speed) && !(await seen(words.searchPlaylist)) && await inRoom());
    await shot('wide-playback');
    await click(words.playback);
  }, async () => !(await seen(words.speed)) && await seen(words.searchPlaylist) && await inRoom());

  // and in the dark theme, which the menu offers and the browser keeps
  await step('a theme chosen in the menu is kept by the browser', async () => {
    await click(words.menu);
    await click(words.theme);
    await click(words.dark.name);
    await type(Key.escape);
    await sleep(300);
    await type(Key.escape);
  }, async () => await page(`localStorage.getItem('niketsu/theme')`) === words.dark.name && await inRoom());
  await shot('wide-dark-1280x800');
  await resize(390, 780);
  await sleep(1000);
  await shot('narrow-dark-390x780');

  await resize(900, 400);
  await step('a low window has the menu over its film, and no way out of a full screen', controls,
    async () => await seen(words.menu) && !(await seen(words.leaveFullScreen)) && await seen(words.position)
      && !(await page('!!document.fullscreenElement')));
  await shot('low');
  await resize(1280, 800);
  await sleep(1000);

  // What shows only a glyph says its name to the pointer that rests on it:
  // that is for the picture, as the control says it only once to who does not
  // see it. What is held here is that the hint takes no click from its control.
  await step('a glyph that the pointer rests on, and that shows its name, still takes the click', async () => {
    const at = await place(words.users);
    await act([{ ...mouse, actions: [{ type: 'pointerMove', x: Math.round(at.x), y: Math.round(at.y), duration: 30 }] }]);
    await sleep(1200);
    await shot('hint');
    await clickAt(at);
    await until('the users lie beside the film', users);
    await click(words.chat);
  }, async () => await inRoom() && !(await users()));

  // A mouse finds how videos are picked: the grip at the end of a row shows
  // under the pointer. The last steps in the room, as a video goes.
  await step('the pointer over a video shows its grip', async () => {
    const [row, end] = [await place('ep2.webm'), await place(words.addToPlaylist)];
    await act([{ ...mouse, actions: [{ type: 'pointerMove', x: Math.round(end.x), y: Math.round(row.y), duration: 30 }] }]);
  }, () => seen(words.move));
  await shot('hover');
  await step('a click on the grip picks the video', () => click(words.move), () => seen(words.remove));
  await step("Remove removes it: both desktops' playlists are without it", () => click(words.remove),
    async () => (await desks()).every(desk => /playlist=1 /.test(desk.line)) && !(await seen('ep2.webm')));
  log(`     pictures in ${shots}`);
}

// A browser grants a full screen only to the window that has the focus, and
// whether a new window gets it is the desktop's to decide: under Wayland one
// started from a terminal often does not, and cannot take it. A click gives it.
const focused = async () => {
  await ask('browsingContext.activate', { context });
  return page('document.hasFocus()');
};
if (process.env.WINDOW && !(await focused())) {
  log('The desktop gave the Firefox window no focus, without which it is granted no full screen:');
  log('click into that window once, and then leave it and the keyboard alone.');
  for (const since = Date.now(); !(await focused()) && Date.now() - since < 60000;) await sleep(500);
  log(await focused() ? 'The window has the focus.' : 'Still no focus after a minute: going on without.');
}

let drew = false;
try {
  await probe();
  await resize(1280, 800);
  drew = await page(`!!document.createElement('canvas').getContext('webgl2')`);
  if (drew) {
    await walk();
  } else {
    log('This browser has no WebGL: the screens cannot be drawn, and the drawn walk was left out.');
  }
} catch (error) {
  failed++;
  log('FAIL', error.message);
} finally {
  if (failed) console.log(console_.slice(-40).join('\n'));
  log(`${drew ? 'Without drawing and drawn' : 'Without drawing only'}: ${failed ? `${failed} FAILED` : 'ALL OK'}`);
  session.close();
  firefox.kill();
  desk.kill();
  server.close();
  server.closeAllConnections();
  process.exitCode = failed ? 1 : 0;
}
