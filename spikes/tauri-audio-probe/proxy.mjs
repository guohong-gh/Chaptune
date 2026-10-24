import http from 'node:http';
import fs from 'node:fs';

const PORT = Number(process.env.PORT || 8787);
const BVID = process.env.PROBE_BVID || 'BV1Xdnc6jEbL';
const NO_STORE = process.env.PROBE_CACHE !== '1';
const UA = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/124 Safari/537.36';
const BILI_HEADERS = { 'User-Agent': UA, Referer: 'https://www.bilibili.com/' };

let descriptor = null;

async function resolveAudio() {
  const view = await (await fetch(`https://api.bilibili.com/x/web-interface/view?bvid=${BVID}`, { headers: BILI_HEADERS })).json();
  const cid = view.data.pages[0].cid;
  const play = await (await fetch(`https://api.bilibili.com/x/player/playurl?bvid=${BVID}&cid=${cid}&fnval=16&fnver=0&fourk=1`, { headers: BILI_HEADERS })).json();
  const audio = play.data.dash.audio.find((a) => a.id === 30280) || play.data.dash.audio[0];
  descriptor = { url: audio.baseUrl, host: new URL(audio.baseUrl).host, expiresAt: Number(new URL(audio.baseUrl).searchParams.get('deadline')) };
  console.log(JSON.stringify({ event: 'resolved', host: descriptor.host, expiresAt: descriptor.expiresAt }));
}

await resolveAudio();

const server = http.createServer(async (req, res) => {
  if (!req.url.startsWith('/audio')) {
    res.writeHead(404); res.end('not found'); return;
  }
  const slow = req.url.includes('slow=1');
  if (!['GET', 'HEAD'].includes(req.method)) {
    res.writeHead(405); res.end('method not allowed'); return;
  }
  const upstreamHeaders = { ...BILI_HEADERS };
  if (req.headers.range) upstreamHeaders.Range = req.headers.range;
  let upstream;
  try {
    upstream = await fetch(descriptor.url, { method: req.method, headers: upstreamHeaders });
  } catch (e) {
    res.writeHead(502); res.end('upstream fetch failed'); return;
  }
  const headers = {
    'Content-Type': 'audio/mp4',
    'Cache-Control': NO_STORE ? 'no-store, no-cache, must-revalidate' : 'public, max-age=3600',
    'Access-Control-Allow-Origin': '*',
    'Access-Control-Expose-Headers': 'Content-Length, Content-Range, Accept-Ranges',
  };
  if (NO_STORE) headers.Pragma = 'no-cache';
  for (const h of ['content-length', 'content-range', 'accept-ranges']) {
    const v = upstream.headers.get(h);
    if (v) headers[h] = v;
  }
  res.writeHead(upstream.status, headers);
  if (req.method === 'HEAD') { res.end(); return; }
  if (!upstream.body) { res.end(); return; }
  let bytes = 0;
  let aborted = false;
  res.on('close', () => {
    if (!res.writableEnded) {
      aborted = true;
      console.log(JSON.stringify({ event: 'client_abort', slow, bytes }));
    }
  });
  try {
    for await (const chunk of upstream.body) {
      bytes += chunk.length;
      if (!res.write(chunk)) await new Promise((r) => res.once('drain', r));
      if (slow) await new Promise((r) => setTimeout(r, 30));
    }
    res.end();
  } catch (e) {
    res.destroy();
  } finally {
    console.log(JSON.stringify({ event: 'proxy', method: req.method, range: req.headers.range || null, status: upstream.status, contentRange: upstream.headers.get('content-range'), bytes, slow, aborted }));
  }
});

server.listen(PORT, '127.0.0.1', () => {
  const actual = server.address().port;
  fs.writeFileSync('src-tauri/port.txt', String(actual));
  console.log(JSON.stringify({ event: 'listening', port: actual, bvid: BVID, noStore: NO_STORE }));
});
