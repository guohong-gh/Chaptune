import http from 'node:http';

const PORT = 8791;
const TOTAL = 100 * 1024 * 1024;
const CHUNK = 64 * 1024;

http.createServer((req, res) => {
  res.writeHead(200, {
    'Content-Type': 'application/octet-stream',
    'Content-Length': TOTAL,
    'Cache-Control': 'no-store',
  });
  let sent = 0;
  const chunk = Buffer.alloc(CHUNK, 0x41);
  const tick = () => {
    if (sent >= TOTAL) { res.end(); return; }
    const n = Math.min(CHUNK, TOTAL - sent);
    sent += n;
    if (!res.write(chunk.subarray(0, n))) {
      res.once('drain', tick);
    } else {
      setTimeout(tick, 1);
    }
  };
  req.on('close', () => console.log(JSON.stringify({ event: 'client_close', sent })));
  res.on('close', () => console.log(JSON.stringify({ event: 'upstream_close', sent })));
  tick();
}).listen(PORT, '127.0.0.1', () => console.log(JSON.stringify({ event: 'listening', port: PORT, total: TOTAL })));
